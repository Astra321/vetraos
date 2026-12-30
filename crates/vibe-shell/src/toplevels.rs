use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self, State, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// Live Wayland toplevel window metadata reported by `labwc` via
/// `zwlr_foreign_toplevel_manager_v1`.
#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub activated: bool,
    pub minimized: bool,
    pub maximized: bool,
}

#[derive(Clone)]
struct LiveHandle {
    info: WindowInfo,
    handle: ZwlrForeignToplevelHandleV1,
}

#[derive(Default)]
struct SharedWindows {
    conn: Option<Connection>,
    seat: Option<wl_seat::WlSeat>,
    list: Vec<LiveHandle>,
}

/// Zero-polling, thread-safe Wayland window tracker for KodaOS's Smooth taskbar.
/// Background thread uses `blocking_dispatch` (0% CPU); dock clicks flush directly
/// over the shared `Connection` with <1ms latency.
#[derive(Clone)]
pub struct ToplevelTracker {
    shared: Arc<Mutex<SharedWindows>>,
}

impl ToplevelTracker {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(SharedWindows::default()));
        let shared_bg = Arc::clone(&shared);

        thread::spawn(move || {
            run_wayland_loop(shared_bg);
        });

        Self { shared }
    }

    pub fn snapshot(&self) -> Vec<WindowInfo> {
        self.shared
            .lock()
            .map(|g| g.list.iter().map(|h| h.info.clone()).collect())
            .unwrap_or_default()
    }

    /// Windows 11 / Smooth taskbar behavior:
    /// - If minimized -> unminimize AND activate (focus)
    /// - If unfocused -> activate (bring to front & focus)
    /// - If currently focused -> minimize
    pub fn toggle_or_focus(&self, id: u64) {
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let Some(item) = guard.list.iter().find(|w| w.info.id == id) else {
            return;
        };
        if item.info.minimized {
            item.handle.unset_minimized();
            if let Some(seat) = &guard.seat {
                item.handle.activate(seat);
            }
        } else if item.info.activated {
            item.handle.set_minimized();
        } else if let Some(seat) = &guard.seat {
            item.handle.activate(seat);
        }
        if let Some(conn) = &guard.conn {
            let _ = conn.flush();
        }
    }

    /// Always unminimize and bring this window to the front.
    pub fn focus(&self, id: u64) {
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        let Some(item) = guard.list.iter().find(|w| w.info.id == id) else {
            return;
        };
        if item.info.minimized {
            item.handle.unset_minimized();
        }
        if let Some(seat) = &guard.seat {
            item.handle.activate(seat);
        }
        if let Some(conn) = &guard.conn {
            let _ = conn.flush();
        }
    }

    /// Cleanly requests the Wayland compositor to close the window (used by right-click menu).
    pub fn close(&self, id: u64) {
        let Ok(guard) = self.shared.lock() else {
            return;
        };
        if let Some(item) = guard.list.iter().find(|w| w.info.id == id) {
            item.handle.close();
            if let Some(conn) = &guard.conn {
                let _ = conn.flush();
            }
        }
    }
}

struct TrackedEntry {
    id: u64,
    handle: ZwlrForeignToplevelHandleV1,
    app_id: String,
    title: String,
    activated: bool,
    minimized: bool,
    maximized: bool,
}

struct TrackerState {
    next_id: u64,
    seat: Option<wl_seat::WlSeat>,
    manager: Option<ZwlrForeignToplevelManagerV1>,
    entries: HashMap<wayland_client::backend::ObjectId, TrackedEntry>,
    order: Vec<wayland_client::backend::ObjectId>,
    shared: Arc<Mutex<SharedWindows>>,
}

impl TrackerState {
    fn publish(&self) {
        let mut list = Vec::with_capacity(self.order.len());
        for oid in &self.order {
            if let Some(e) = self.entries.get(oid) {
                if e.app_id.is_empty() && e.title.is_empty() {
                    continue;
                }
                list.push(LiveHandle {
                    info: WindowInfo {
                        id: e.id,
                        app_id: e.app_id.clone(),
                        title: e.title.clone(),
                        activated: e.activated,
                        minimized: e.minimized,
                        maximized: e.maximized,
                    },
                    handle: e.handle.clone(),
                });
            }
        }
        if let Ok(mut guard) = self.shared.lock() {
            guard.seat = self.seat.clone();
            guard.list = list;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for TrackerState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "wl_seat" && state.seat.is_none() {
                let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(5), qh, ());
                state.seat = Some(seat);
            } else if interface == "zwlr_foreign_toplevel_manager_v1" && state.manager.is_none() {
                let mgr = registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(
                    name,
                    version.min(3),
                    qh,
                    (),
                );
                state.manager = Some(mgr);
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for TrackerState {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for TrackerState {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
            let oid = toplevel.id();
            let id = state.next_id;
            state.next_id = state.next_id.wrapping_add(1);
            state.order.push(oid.clone());
            state.entries.insert(
                oid,
                TrackedEntry {
                    id,
                    handle: toplevel,
                    app_id: String::new(),
                    title: String::new(),
                    activated: false,
                    minimized: false,
                    maximized: false,
                },
            );
        }
    }

    wayland_client::event_created_child!(TrackerState, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for TrackerState {
    fn event(
        state: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let oid = handle.id();
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
                if let Some(e) = state.entries.get_mut(&oid) {
                    e.title = title;
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                if let Some(e) = state.entries.get_mut(&oid) {
                    e.app_id = app_id;
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::State { state: raw } => {
                if let Some(e) = state.entries.get_mut(&oid) {
                    let mut activated = false;
                    let mut minimized = false;
                    let mut maximized = false;
                    for chunk in raw.chunks_exact(4) {
                        let val = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        if val == State::Activated as u32 {
                            activated = true;
                        } else if val == State::Minimized as u32 {
                            minimized = true;
                        } else if val == State::Maximized as u32 {
                            maximized = true;
                        }
                    }
                    e.activated = activated;
                    e.minimized = minimized;
                    e.maximized = maximized;
                }
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => {
                state.publish();
            }
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                state.entries.remove(&oid);
                state.order.retain(|x| x != &oid);
                state.publish();
                handle.destroy();
            }
            _ => {}
        }
    }
}

fn run_wayland_loop(shared: Arc<Mutex<SharedWindows>>) {
    let Ok(conn) = Connection::connect_to_env() else {
        return;
    };
    if let Ok(mut guard) = shared.lock() {
        guard.conn = Some(conn.clone());
    }
    let display = conn.display();
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    let _registry = display.get_registry(&qh, ());

    let mut state = TrackerState {
        next_id: 1,
        seat: None,
        manager: None,
        entries: HashMap::new(),
        order: Vec::new(),
        shared,
    };

    if queue.roundtrip(&mut state).is_err() {
        return;
    }
    if queue.roundtrip(&mut state).is_err() {
        return;
    }
    state.publish();

    while queue.blocking_dispatch(&mut state).is_ok() {}
}

/// Smart matching between a pinned VetraOS dock app ID and a Wayland window's `app_id` / `title`.
/// Avoids browser tabs (e.g. claude.ai in Chromium) hijacking native desktop app dock icons.
pub fn window_matches_pinned(pinned_id: &str, win: &WindowInfo) -> bool {
    let aid = win.app_id.to_lowercase();
    let title = win.title.to_lowercase();
    let is_browser = aid.contains("chrom") || aid.contains("firefox") || aid.contains("brave");
    match pinned_id {
        "chromium" => aid.contains("chrom") || (aid.is_empty() && title.contains("chromium")),
        "antigravity" => aid.contains("antigravity") || (!is_browser && title.contains("antigravity")),
        "ai-studio" => aid.contains("ai-studio") || title.contains("vetra ai studio"),
        "claude-desktop" => aid.contains("claude") || (!is_browser && aid.is_empty() && title.contains("claude")),
        "vscode" => {
            aid == "code"
                || aid.contains("code-url-handler")
                || aid.contains("visual studio code")
                || (!is_browser && title.contains("visual studio code"))
        }
        "zed" => aid.contains("zed") || (!is_browser && (title.ends_with("— zed") || title.ends_with("- zed"))),
        "files" => {
            aid.contains("vetra-files")
                || title.contains("vetra files")
                || aid.contains("thunar")
                || aid.contains("cosmic-files")
                || aid.contains("file-manager")
                || (!is_browser && title.contains("thunar"))
        }
        "terminal" => aid.contains("alacritty"),
        _ => aid == pinned_id,
    }
}
