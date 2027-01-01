//! Notices when a screen goes away.
//!
//! When a screen is switched off or unplugged, and on many computers also during sleep, labwc
//! closes the surface of the bar for good. The window library does not pass this on: the program
//! would go on without ever being seen again. The way back is a new start.

use std::collections::HashSet;
use std::sync::mpsc::{channel, Sender};
use std::thread;
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, QueueHandle};

/// "Stopped on purpose": `koda-desktop-start` then starts the bar again and counts no crash.
const START_AGAIN: i32 = 143;

struct Screens {
    there: HashSet<u32>,
    first: Option<Sender<()>>,
}

impl Screens {
    fn added(&mut self, name: u32, interface: &str) {
        if interface == "wl_output" {
            self.there.insert(name);
            if let Some(first) = self.first.take() {
                let _ = first.send(());
            }
        }
    }

    /// Whether this was a screen. Any screen counts: the bar does not know which one it is on.
    fn removed(&mut self, name: u32) -> bool {
        self.there.remove(&name)
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for Screens {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global { name, interface, .. } => state.added(name, &interface),
            wl_registry::Event::GlobalRemove { name } if state.removed(name) => {
                eprintln!("[koda-bar] A screen went away, starting again");
                std::process::exit(START_AGAIN);
            }
            _ => {}
        }
    }
}

/// Waits until there is a screen, and from then on ends the program when one goes away.
/// Without a connection it returns at once, and the window library reports the error.
pub fn wait_for_screen_and_watch() {
    let (first, ready) = channel();
    // One connection for both, so that nothing is missed in between
    thread::spawn(move || {
        let Ok(conn) = Connection::connect_to_env() else {
            return;
        };
        let mut queue = conn.new_event_queue();
        let _registry = conn.display().get_registry(&queue.handle(), ());
        let mut state = Screens { there: HashSet::new(), first: Some(first) };
        while queue.blocking_dispatch(&mut state).is_ok() {}
    });
    let _ = ready.recv();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_screen_and_notices_only_screens() {
        let (first, ready) = channel();
        let mut s = Screens { there: HashSet::new(), first: Some(first) };
        s.added(1, "wl_seat");
        assert!(ready.try_recv().is_err(), "a keyboard is no screen");
        s.added(2, "wl_output");
        assert!(ready.try_recv().is_ok());
        assert!(!s.removed(1), "a keyboard was unplugged");
        assert!(s.removed(2));
        assert!(!s.removed(2));
    }
}
