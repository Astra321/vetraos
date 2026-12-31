//! One running AI answer: lets the window stop it and show the text while it is being written.
//!
//! An answer runs on one thread, so the running turn is kept per thread. Model calls and shell
//! commands ask `cancelled()` without every function in between having to pass a handle along.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

/// Shown instead of an answer that the person stopped.
pub const STOPPED_NOTE: &str = "[Stopped]";

#[derive(Debug, Default)]
struct Progress {
    text: String,
    step: String,
}

/// Shared between the window and the thread that writes the answer.
#[derive(Debug, Clone, Default)]
pub struct TurnHandle {
    stop: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    chat_id: String,
    beyond_limit: Arc<AtomicBool>,
    /// The model has said what matters; the rest of this one call is not needed
    enough: Arc<AtomicBool>,
}

impl TurnHandle {
    pub fn new(chat_id: &str) -> Self {
        Self { chat_id: chat_id.to_string(), ..Self::default() }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The person was told that the monthly limit is reached and wants to go on.
    pub fn allow_beyond_limit(&self) {
        self.beyond_limit.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// `(text written so far, what is happening right now)`
    pub fn progress(&self) -> (String, String) {
        let p = self.progress.lock().unwrap_or_else(|e| e.into_inner());
        (p.text.clone(), p.step.clone())
    }
}

pub(crate) type Sink = Box<dyn FnMut(&str)>;

thread_local! {
    static CURRENT: RefCell<Option<TurnHandle>> = const { RefCell::new(None) };
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// While `f` runs, new text of the model goes to `sink`, which decides what is shown.
pub(crate) fn with_sink<R>(sink: Sink, f: impl FnOnce() -> R) -> R {
    struct Remove;
    impl Drop for Remove {
        fn drop(&mut self) {
            SINK.with(|s| *s.borrow_mut() = None);
        }
    }
    SINK.with(|s| *s.borrow_mut() = Some(sink));
    let _remove = Remove;
    f()
}

/// Runs `f` as the turn `handle` belongs to.
pub fn run_in_turn<R>(handle: &TurnHandle, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<TurnHandle>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(CURRENT.with(|c| c.borrow_mut().replace(handle.clone())));
    f()
}

/// The running call should end: somebody pressed Stop, or the rest is not needed.
pub fn cancelled() -> bool {
    CURRENT.with(|c| c.borrow().as_ref().is_some_and(|t| t.is_stopped() || t.enough.load(Ordering::Relaxed)))
}

/// Ends the running call of the model without stopping the turn. Has to be taken back afterwards.
pub(crate) fn enough(yes: bool) {
    CURRENT.with(|c| {
        if let Some(turn) = c.borrow().as_ref() {
            turn.enough.store(yes, Ordering::Relaxed);
        }
    });
}

pub(crate) fn may_go_beyond_limit() -> bool {
    CURRENT.with(|c| c.borrow().as_ref().is_some_and(|t| t.beyond_limit.load(Ordering::Relaxed)))
}

pub(crate) fn current_chat() -> String {
    CURRENT.with(|c| c.borrow().as_ref().map(|t| t.chat_id.clone()).unwrap_or_default())
}

fn update(f: impl FnOnce(&mut Progress)) {
    CURRENT.with(|c| {
        if let Some(turn) = c.borrow().as_ref() {
            f(&mut turn.progress.lock().unwrap_or_else(|e| e.into_inner()));
        }
    });
}

/// Takes text that the model has just written.
pub(crate) fn publish(delta: &str) {
    match SINK.with(|s| s.borrow_mut().take()) {
        Some(mut sink) => {
            sink(delta);
            SINK.with(|s| *s.borrow_mut() = Some(sink));
        }
        None => show(delta),
    }
}

/// Adds text to what the window shows.
pub(crate) fn show(delta: &str) {
    update(|p| p.text.push_str(delta));
}

/// The text of the current step.
pub(crate) fn written() -> String {
    CURRENT.with(|c| c.borrow().as_ref().map(|t| t.progress().0).unwrap_or_default())
}

/// Says what is happening and keeps the text.
pub(crate) fn set_step(what: &str) {
    update(|p| p.step = what.to_string());
}

/// Says what is happening, and starts with an empty text again.
pub(crate) fn step(what: &str) {
    update(|p| {
        p.text.clear();
        p.step = what.to_string();
    });
}

/// Ends a program together with everything it started. The program must lead its own process
/// group, as `timeout` and `setsid` make sure of.
pub(crate) fn signal_group(pid: u32, signal: &str) {
    let _ = Command::new("kill")
        .args([signal, "--", &format!("-{pid}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn stop_child(child: &mut Child) {
    #[cfg(unix)]
    {
        signal_group(child.id(), "-TERM");
        let until = Instant::now() + Duration::from_millis(600);
        while Instant::now() < until {
            if matches!(child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        signal_group(child.id(), "-KILL");
    }
    let _ = child.kill();
}

/// Waits for a program, or ends it when the turn is stopped. The bool says whether it was ended.
pub(crate) fn wait_or_stop(child: &mut Child) -> std::io::Result<(ExitStatus, bool)> {
    let mut pause = 5;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status, false));
        }
        if cancelled() {
            stop_child(child);
            return Ok((child.wait()?, true));
        }
        std::thread::sleep(Duration::from_millis(pause));
        pause = (pause * 2).min(60);
    }
}

pub(crate) struct Finished {
    pub status: ExitStatus,
    pub stderr: String,
    pub stopped: bool,
}

/// Runs a program and hands over its output line by line while it runs.
pub(crate) fn stream_lines(
    cmd: &mut Command,
    input: Option<&[u8]>,
    mut on_line: impl FnMut(&str),
) -> std::io::Result<Finished> {
    let mut child = cmd
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(bytes);
    }
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(out);
            let mut raw = Vec::new();
            while matches!(reader.read_until(b'\n', &mut raw), Ok(n) if n > 0) {
                let line = String::from_utf8_lossy(&raw).trim_end_matches(['\r', '\n']).to_string();
                raw.clear();
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    let err_pipe = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut raw = Vec::new();
        if let Some(pipe) = err_pipe {
            let _ = pipe.take(64 * 1024).read_to_end(&mut raw);
        }
        String::from_utf8_lossy(&raw).trim().to_string()
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(line) => on_line(&line),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if cancelled() {
            break;
        }
    }
    let (status, stopped) = wait_or_stop(&mut child)?;
    // A background program may keep the pipe open, so an ended turn does not wait for it
    let stderr = if stopped { String::new() } else { errors.join().unwrap_or_default() };
    Ok(Finished { status, stderr, stopped })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(unix))]
    use std::time::Instant;

    #[test]
    fn stop_ends_a_running_program_quickly() {
        let turn = TurnHandle::new("chat-1");
        let mut lines = Vec::new();
        let mut began = Instant::now();
        let done = run_in_turn(&turn, || {
            stream_lines(Command::new("sh").args(["-c", "echo one; exec sleep 20"]), None, |l| {
                lines.push(l.to_string());
                // Once it runs, and while it says nothing: starting it can take long on a busy computer
                began = Instant::now();
                let other = turn.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    other.stop();
                });
            })
        })
        .unwrap();
        assert!(done.stopped);
        assert_eq!(lines, ["one"]);
        assert!(began.elapsed() < Duration::from_secs(3), "took {:?}", began.elapsed());
        assert!(!cancelled(), "a finished turn must not stop the next one");
    }

    #[test]
    fn progress_is_visible_from_another_thread() {
        let turn = TurnHandle::new("c");
        run_in_turn(&turn, || {
            step("Writing");
            publish("Hel");
            publish("lo");
        });
        assert_eq!(turn.progress(), ("Hello".to_string(), "Writing".to_string()));
        publish("ignored outside a turn");
        assert_eq!(turn.progress().0, "Hello");
    }

    #[test]
    fn input_and_errors_are_passed_on() {
        let mut out = String::new();
        let done = stream_lines(
            Command::new("sh").args(["-c", "cat; echo oops >&2; exit 3"]),
            Some("a\nمرحبا".as_bytes()),
            |l| {
                out.push_str(l);
                out.push('|');
            },
        )
        .unwrap();
        assert_eq!((out.as_str(), done.stderr.as_str(), done.status.code()), ("a|مرحبا|", "oops", Some(3)));
    }
}
