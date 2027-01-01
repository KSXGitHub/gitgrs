use super::{
    input::KEY_A,
    observer::{Observer, eventually},
    probe::TestWindow,
};
use egui::{Event, Theme, pos2, vec2};
use gitgrs_fixture::XServer;
use gitgrs_platform::{ResizeEdge, ThemePreference};
use pretty_assertions::assert_eq;
use x11rb::{
    CURRENT_TIME, NONE,
    protocol::{
        Event as XEvent,
        sync::ConnectionExt as _,
        xproto::{
            AtomEnum, CONFIGURE_NOTIFY_EVENT, ConfigureNotifyEvent, ConnectionExt as _, EventMask,
            GrabMode, GrabStatus, PropMode, Window,
        },
    },
    wrapper::ConnectionExt as _,
};

/// Write settings in the form of <https://specifications.freedesktop.org/xsettings-spec/>.
fn settings(theme: &str, dots_per_inch: i32) -> Vec<u8> {
    let pad = |bytes: &mut Vec<u8>| bytes.resize(bytes.len().next_multiple_of(4), 0);
    let begin = |bytes: &mut Vec<u8>, kind: u8, name: &str| {
        bytes.extend([kind, 0]);
        bytes.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        bytes.extend(name.as_bytes());
        pad(bytes);
        bytes.extend([0; 4]);
    };
    let mut bytes = vec![0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0];
    begin(&mut bytes, 1, "Net/ThemeName");
    bytes.extend(u32::try_from(theme.len()).unwrap().to_le_bytes());
    bytes.extend(theme.as_bytes());
    pad(&mut bytes);
    begin(&mut bytes, 0, "Xft/DPI");
    bytes.extend((dots_per_inch * 1024).to_le_bytes());
    bytes
}

impl Observer {
    fn set_property8(&self, window: Window, name: &str, kind: u32, bytes: &[u8]) {
        self.connection
            .change_property8(PropMode::REPLACE, window, self.atom(name), kind, bytes)
            .unwrap()
            .check()
            .unwrap();
    }

    fn set_atoms(&self, window: Window, name: &str, atoms: &[&str]) {
        let atoms: Vec<_> = atoms.iter().map(|atom| self.atom(atom)).collect();
        self.connection
            .change_property32(
                PropMode::REPLACE,
                window,
                self.atom(name),
                AtomEnum::ATOM,
                &atoms,
            )
            .unwrap()
            .check()
            .unwrap();
    }

    fn publish(&self, manager: Window, settings: &[u8]) {
        let name = "_XSETTINGS_SETTINGS";
        self.set_property8(manager, name, self.atom(name), settings);
    }

    /// Become the program that tells the others about the settings of the desktop.
    fn manage_settings(&self) -> Window {
        let manager = self.hidden_window();
        let selection = self.atom("_XSETTINGS_S0");
        self.connection
            .set_selection_owner(manager, selection, CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        manager
    }

    fn announce(&self, manager: Window) {
        let kind = self.atom("MANAGER");
        let data = [CURRENT_TIME, self.atom("_XSETTINGS_S0"), manager, 0, 0];
        let message = x11rb::protocol::xproto::ClientMessageEvent::new(32, self.root, kind, data);
        self.connection
            .send_event(false, self.root, EventMask::STRUCTURE_NOTIFY, message)
            .unwrap()
            .check()
            .unwrap();
    }

    /// Pass for a window manager that knows some requests.
    fn support(&self, requests: &[&str]) {
        self.set_atoms(self.root, "_NET_SUPPORTED", requests);
        self.watch(self.root, EventMask::SUBSTRUCTURE_NOTIFY);
    }

    /// Wait for a request to the window manager.
    /// Grab the pointer, which fails while another program has it.
    fn take_pointer_for_a_moment(&self) {
        let mode = GrabMode::ASYNC;
        let mask = EventMask::BUTTON_RELEASE;
        let grab = self
            .connection
            .grab_pointer(false, self.root, mask, mode, mode, NONE, NONE, CURRENT_TIME)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(grab.status, GrabStatus::SUCCESS);
        let cookie = self.connection.ungrab_pointer(CURRENT_TIME);
        cookie.unwrap().check().unwrap();
    }

    fn request(&self, kind: &str) -> [u32; 5] {
        let atom = self.atom(kind);
        self.wait_for(kind, |event| match event {
            XEvent::ClientMessage(message) if message.type_ == atom => {
                Some(message.data.as_data32())
            }
            _ => None,
        })
    }
}

#[test]
fn the_window_follows_the_settings_of_the_desktop() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Settings");
    let manager = observer.manage_settings();
    observer.publish(manager, &settings("Adwaita-dark", 96));
    observer.announce(manager);
    window.wait_for("a dark theme", |report| {
        report.state.theme == ThemePreference::Dark
    });
    assert_eq!(window.ask(|ui| ui.ctx().theme()), Theme::Dark);

    observer.publish(manager, &settings("Adwaita", 192));
    let report = window.wait_for("a light theme", |report| {
        report.state.theme == ThemePreference::Light
    });
    assert_eq!(window.ask(|ui| ui.ctx().theme()), Theme::Light);
    assert_eq!(report.state.scale.factor(), 2.0);
    eventually("window of twice as many pixels", || {
        let geometry = observer
            .connection
            .get_geometry(window.id)
            .unwrap()
            .reply()
            .unwrap();
        ((geometry.width, geometry.height) == (800, 600)).then_some(())
    });
    window.wait_for("as many points as before", |report| {
        report.state.size == vec2(400.0, 300.0)
    });

    observer
        .connection
        .destroy_window(manager)
        .unwrap()
        .check()
        .unwrap();
    window.wait_for("no settings", |report| {
        report.state.theme == ThemePreference::Unknown && report.state.scale.factor() == 1.0
    });
    window.close();
}

#[test]
fn the_scale_follows_the_resources() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let set = |resources: &[u8]| {
        let kind = AtomEnum::STRING.into();
        observer.set_property8(observer.root, "RESOURCE_MANAGER", kind, resources);
    };
    set(b"Xft.dpi:\t144\n");
    let window = TestWindow::open(&server, &observer, "Resources");
    let report = window.wait_for("a frame", |_| true);
    assert_eq!(report.state.scale.factor(), 1.5);
    set(b"Xft.dpi:\t96\n");
    window.wait_for("a new scale", |report| report.state.scale.factor() == 1.0);
    window.close();
}

#[test]
fn the_window_manager_maximizes_and_minimizes() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    observer.support(&["_NET_WM_STATE"]);
    let window = TestWindow::open(&server, &observer, "States");
    let both = [
        "_NET_WM_STATE_MAXIMIZED_HORZ",
        "_NET_WM_STATE_MAXIMIZED_VERT",
    ];

    window.order(|_, window| window.toggle_maximize());
    let [action, first, second, ..] = observer.request("_NET_WM_STATE");
    assert_eq!(action, 2, "toggle");
    let mut states = [first, second];
    states.sort_unstable();
    let mut expected = both.map(|name| observer.atom(name));
    expected.sort_unstable();
    assert_eq!(states, expected);

    observer.set_atoms(window.id, "_NET_WM_STATE", &both);
    window.wait_for("a maximized window", |report| report.state.is_maximized);
    observer.set_atoms(window.id, "_NET_WM_STATE", &both[..1]);
    window.wait_for("a half maximized window", |report| {
        !report.state.is_maximized
    });

    window.order(|_, window| window.minimize());
    let iconic = 3;
    assert_eq!(observer.request("WM_CHANGE_STATE")[0], iconic);
    window.close();
}

/// The window manager keeps the release, which the app would wait for.
#[test]
fn a_drag_is_handed_over_to_the_window_manager() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    observer.support(&["_NET_WM_MOVERESIZE"]);
    let window = TestWindow::open(&server, &observer, "Drags");
    observer.move_pointer((30, 20));
    let is_press = |event: &Event| matches!(event, Event::PointerButton { pressed: true, .. });
    let is_release = |event: &Event| matches!(event, Event::PointerButton { pressed: false, .. });
    let (move_by_mouse, south_east, from_app) = (8, 4, 1);

    observer.hold_button(1);
    window.events_until("the press", is_press);
    window.order(|_, window| window.begin_move());
    let request = observer.request("_NET_WM_MOVERESIZE");
    assert_eq!(request, [30, 20, move_by_mouse, 1, from_app]);
    observer.take_pointer_for_a_moment();
    window.events_until("the release", is_release);
    observer.release_button(1);

    observer.hold_button(1);
    window.events_until("the press", is_press);
    window.order(|_, window| window.begin_resize(ResizeEdge::SouthEast));
    let request = observer.request("_NET_WM_MOVERESIZE");
    assert_eq!(request, [30, 20, south_east, 1, from_app]);
    window.events_until("the release", is_release);
    observer.release_button(1);
    window.close();
}

#[test]
fn the_menu_of_the_window_manager_shows_up_where_it_is_asked_for() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Menu");
    assert!(!window.wait_for("a frame", |_| true).state.has_window_menu);
    observer.support(&["_GTK_SHOW_WINDOW_MENU"]);
    window.wait_for("a menu", |report| report.state.has_window_menu);
    window.order(|_, window| window.show_window_menu(pos2(12.0, 34.0)));
    let [_, x, y, ..] = observer.request("_GTK_SHOW_WINDOW_MENU");
    assert_eq!((x, y), (12, 34));
    window.close();
}

#[test]
fn the_window_manager_raises_a_window() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    observer.support(&["_NET_ACTIVE_WINDOW"]);
    let window = TestWindow::open(&server, &observer, "Raising");
    window.handle.raise();
    let [source, ..] = observer.request("_NET_ACTIVE_WINDOW");
    assert_eq!(source, 1, "an app asks");
    window.close();
}

/// Tell a window its size, as any program can.
fn claim_size(observer: &Observer, window: &TestWindow, (width, height): (u16, u16)) {
    let notice = ConfigureNotifyEvent {
        response_type: CONFIGURE_NOTIFY_EVENT,
        event: window.id,
        window: window.id,
        width,
        height,
        ..ConfigureNotifyEvent::default()
    };
    let mask = EventMask::STRUCTURE_NOTIFY;
    let cookie = observer
        .connection
        .send_event(false, window.id, mask, notice);
    cookie.unwrap().check().unwrap();
}

#[test]
fn the_server_alone_is_believed_about_the_size() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Size");
    claim_size(&observer, &window, (65_535, 65_535));
    observer.press_key(KEY_A);
    let is_text = |event: &Event| matches!(event, Event::Text(_));
    let report = window.wait_for("a key", |report| report.events.iter().any(is_text));
    assert_eq!(report.state.size, vec2(400.0, 300.0));
    window.close();
}

/// A window manager waits for the answer before it shows the window again, even when the
/// size turns out to be the old one.
#[test]
fn every_announced_size_is_acknowledged() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Sizes");
    // The cursor of a field blinks, which draws frames of its own.
    window.without_field();
    let counter = observer.numbers(window.id, "_NET_WM_SYNC_REQUEST_COUNTER")[0];
    for number in [7, 8, 9] {
        let request = observer.atom("_NET_WM_SYNC_REQUEST");
        let value = [request, CURRENT_TIME, number, 1, 0];
        observer.tell(window.id, "WM_PROTOCOLS", value);
        // A window that does not change hears of its size from the window manager.
        claim_size(&observer, &window, (400, 300));
        eventually("acknowledgement", || {
            let value = observer
                .connection
                .sync_query_counter(counter)
                .unwrap()
                .reply();
            let value = value.unwrap().counter_value;
            ((value.hi, value.lo) == (1, number)).then_some(())
        });
    }
    window.close();
}
