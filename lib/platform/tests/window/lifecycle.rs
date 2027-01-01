use super::{
    input::KEY_A,
    observer::{Observer, eventually},
    probe::{Beginning, PATIENCE, TestWindow, options},
};
use egui::{Color32, ColorImage, Event, Ui, vec2};
use gitgrs_fixture::XServer;
use gitgrs_platform::{
    Decorations, Environment, PlatformError, Scale, ThemePreference, WindowHandle, WindowOptions,
    run,
};
use pretty_assertions::assert_eq;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    properties::WmSizeHints,
    protocol::{
        Event as XEvent,
        xproto::{ConfigureWindowAux, ConnectionExt, EventMask},
    },
};

/// The word of `_MOTIF_WM_HINTS` that holds the decorations.
const DECORATIONS: usize = 2;

#[test]
fn a_window_introduces_itself_to_the_desktop() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Bản sao");
    let property = |name| observer.property(window.id, name);
    assert_eq!(property("_NET_WM_NAME"), "Bản sao".as_bytes());
    assert_eq!(property("WM_CLASS"), b"gitgrs-test\0gitgrs-test\0");
    let process = observer.numbers(window.id, "_NET_WM_PID");
    assert_eq!(process, [std::process::id()]);
    let hints = observer.numbers(window.id, "_MOTIF_WM_HINTS");
    assert_eq!(hints[DECORATIONS], 0, "the app draws the title bar");

    window.order(|_, window| window.set_title("Lịch sử"));
    eventually("new title", || {
        (property("_NET_WM_NAME") == "Lịch sử".as_bytes()).then_some(())
    });
    window.close();
}

#[test]
fn a_window_begins_as_its_options_say() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let red = Color32::from_rgb(255, 0, 0);
    let clear = Color32::from_rgba_unmultiplied(0, 0, 255, 128);
    let unusable = ColorImage::filled([2000, 2000], red);
    let options = WindowOptions {
        is_maximized: true,
        decorations: Decorations::Server,
        icons: vec![unusable, ColorImage::new([2, 1], vec![red, clear])],
        min_size: vec2(200.0, 100.0),
        ..options(&server, "Options")
    };
    let window = TestWindow::open_with(&observer, options, Beginning::default());
    let numbers = |name| observer.numbers(window.id, name);
    let maximized = [
        "_NET_WM_STATE_MAXIMIZED_HORZ",
        "_NET_WM_STATE_MAXIMIZED_VERT",
    ];
    assert_eq!(
        numbers("_NET_WM_STATE"),
        maximized.map(|name| observer.atom(name)),
    );
    assert_eq!(numbers("_MOTIF_WM_HINTS")[DECORATIONS], 1);
    assert_eq!(numbers("_NET_WM_ICON"), [2, 1, 0xffff_0000, 0x8000_00ff]);
    let hints = WmSizeHints::get_normal_hints(&observer.connection, window.id);
    let hints = hints.unwrap().reply().unwrap().unwrap();
    assert_eq!(hints.min_size, Some((200, 100)));
    window.close();
}

#[test]
fn a_window_begins_no_larger_than_the_screen() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let screen = &observer.connection.setup().roots[0];
    let size = vec2(300.0, 5000.0);
    let options = WindowOptions {
        size,
        ..options(&server, "Large")
    };
    let window = TestWindow::open_with(&observer, options, Beginning::default());
    let geometry = observer.connection.get_geometry(window.id).unwrap();
    let geometry = geometry.reply().unwrap();
    assert_eq!(
        (geometry.width, geometry.height),
        (300, screen.height_in_pixels),
    );
    window.close();
}

/// A window on another workspace would draw for nobody.
#[test]
fn an_unmapped_window_hardly_draws() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Busy");
    let count_frames = || {
        let end = Instant::now() + Duration::from_millis(200);
        let mut count = 0;
        while window.has_frame_within(end.saturating_duration_since(Instant::now())) {
            window.order(|ui, _| ui.ctx().request_repaint());
            count += 1;
        }
        count
    };
    // However busy the computer is, one frame follows the other while there is a window.
    for _ in 0..5 {
        window.order(|ui, _| ui.ctx().request_repaint());
        assert!(window.has_frame_within(PATIENCE));
    }
    let cookie = observer.connection.unmap_window(window.id);
    cookie.unwrap().check().unwrap();
    // A frame may be on its way.
    count_frames();
    assert!(count_frames() <= 1);
    window.close();
}

#[test]
fn a_window_closes_when_it_is_asked_to() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Closing");
    observer.ask_to_close(window.id);
    window.closes_well();
}

#[test]
fn an_app_may_refuse_to_close() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let beginning = Beginning {
        refuses_to_close: true,
        ..Beginning::default()
    };
    let window = TestWindow::open_with(&observer, options(&server, "Unsaved"), beginning);
    window.settle();
    observer.ask_to_close(window.id);
    window.wait_for("a question", |_| true);
    assert!(observer.is_mapped(window.id));
    // An app that closes its window by itself is not asked.
    window.close();
}

#[test]
fn a_window_answers_that_it_is_alive() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Alive");
    observer.watch(observer.root, EventMask::SUBSTRUCTURE_NOTIFY);
    let ping = [observer.atom("_NET_WM_PING"), 1234, window.id, 0, 0];
    observer.tell(window.id, "WM_PROTOCOLS", ping);
    let pong = observer.wait_for("answer", |event| match event {
        XEvent::ClientMessage(message) => Some((message.window, message.data.as_data32())),
        _ => None,
    });
    assert_eq!(pong, (observer.root, ping));
    window.close();
}

#[test]
fn a_resize_reaches_the_app() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Resizing");
    for (width, height) in [(401, 300), (700, 500), (250, 120)] {
        let size = ConfigureWindowAux::new().width(width).height(height);
        let cookie = observer.connection.configure_window(window.id, &size);
        cookie.unwrap().check().unwrap();
        let expected = vec2(width as f32, height as f32);
        window.wait_for("the new size", |report| report.state.size == expected);
    }
    window.close();
}

#[test]
fn a_scaled_window_has_more_pixels() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let options = WindowOptions {
        scale_override: Some(Scale::new(1.5).unwrap()),
        ..options(&server, "Scaled")
    };
    let window = TestWindow::open_with(&observer, options, Beginning::default());
    let cookie = observer.connection.get_geometry(window.id).unwrap();
    let geometry = cookie.reply().unwrap();
    assert_eq!((geometry.width, geometry.height), (600, 450));
    let pixels_per_point = window.ask(|ui| ui.pixels_per_point());
    assert_eq!(pixels_per_point, 1.5);
    let size = window.ask(|ui| ui.ctx().content_rect().size());
    assert_eq!(size, vec2(400.0, 300.0));
    let report = window.wait_for("a frame", |_| true);
    assert_eq!(report.state.size, vec2(400.0, 300.0));
    assert_eq!(report.state.theme, ThemePreference::Unknown);
    window.close();
}

#[test]
fn a_window_rests_until_it_is_woken() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Resting");
    window
        .context
        .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
    window.settle();
    assert!(!window.has_frame_within(Duration::from_millis(500)));

    let (handle, context) = (window.handle.clone(), window.context.clone());
    let wakers: [Box<dyn FnOnce() + Send>; 2] = [
        Box::new(move || handle.wake()),
        Box::new(move || context.request_repaint()),
    ];
    for wake in wakers {
        thread::Builder::new().spawn(wake).unwrap();
        assert!(window.has_frame_within(PATIENCE));
        window.settle();
    }
    window.close();
}

#[test]
fn a_raised_window_gets_the_focus() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let first = TestWindow::open(&server, &observer, "First");
    let second = TestWindow::open(&server, &observer, "Second");
    first.wait_for("no focus", |report| !report.state.is_focused);
    first.handle.raise();
    first.wait_for("the focus", |report| report.state.is_focused);
    let tree = observer.connection.query_tree(observer.root).unwrap();
    let windows = tree.reply().unwrap().children;
    let place = |id| windows.iter().position(|window| *window == id);
    assert!(place(first.id) > place(second.id), "{windows:?}");
    first.close();
    second.close();
}

#[test]
fn a_frame_that_panics_is_reported_to_the_app() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Panicking");
    window.without_field();
    window.order(|_, _| panic!("on purpose"));
    let report = window.wait_for("a panic", |report| !report.panics.is_empty());
    assert_eq!(report.panics, ["on purpose"]);
    window.close();
}

/// egui and its plugins run code after the app, and that may panic as well.
#[test]
fn a_panic_outside_the_app_is_reported_to_the_app() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Panicking plugin");
    let is_over = AtomicBool::new(false);
    let fail_once = move |_: &mut Ui| {
        assert!(is_over.swap(true, Ordering::Relaxed), "after the app");
    };
    window.context.on_end_pass("fail once", Arc::new(fail_once));
    window.handle.wake();
    let report = window.wait_for("a panic", |report| !report.panics.is_empty());
    assert_eq!(report.panics, ["after the app"]);
    observer.press_key(KEY_A);
    window.wait_for("a later key", |report| report.text == "a");
    window.close();
}

#[test]
fn a_lost_server_is_an_error() {
    let Some(mut server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Losing");
    server.kill();
    let error = window.wait_for_end().unwrap();
    assert!(matches!(error, PlatformError::Connection(_)), "{error:?}");
}

#[test]
fn a_display_that_cannot_be_used_is_an_error() {
    struct Nothing;
    impl gitgrs_platform::App for Nothing {
        fn frame(&mut self, _: &mut egui::Ui, _: &mut gitgrs_platform::Window) {}
    }
    let open = |display: Option<&str>| {
        let options = WindowOptions {
            environment: Environment {
                display: display.map(str::to_owned),
                ..Environment::default()
            },
            ..WindowOptions::new("gitgrs-test", "Absent")
        };
        run(options, |_, _: &WindowHandle| {
            Ok::<_, PlatformError>(Nothing)
        })
        .unwrap_err()
    };
    assert!(matches!(open(None), PlatformError::NoDisplay));
    let absent = open(Some(":54321"));
    assert!(
        matches!(absent, PlatformError::Connect { .. }),
        "{absent:?}",
    );
    assert!(absent.to_string().contains(":54321"), "{absent}");
}

/// A click on a link of egui, which there is no portal for.
#[test]
fn a_link_that_cannot_be_opened_does_no_harm() {
    let Some(server) = XServer::start() else {
        return;
    };
    let observer = Observer::new(&server);
    let window = TestWindow::open(&server, &observer, "Link");
    window.order(|ui, _| {
        ui.ctx()
            .open_url(egui::OpenUrl::new_tab("https://example.org/"))
    });
    window.settle();
    observer.press_key(38);
    window.events_until("a key", |event| matches!(event, Event::Text(_)));
    window.close();
}
