use crate::{
    App, Environment, PlatformError, ThemePreference, Window, WindowOptions,
    dbus::{
        Body, Signal,
        fake::{ANSWERER, FakeBus},
    },
    run,
};
use egui::Ui;
use gitgrs_fixture::XServer;
use pretty_assertions::assert_eq;
use std::{
    sync::mpsc::{Sender, channel},
    thread,
    time::Duration,
};

const PATIENCE: Duration = Duration::from_secs(20);

/// Tells the theme in every frame, and ends with the first dark one.
struct UntilDark(Sender<ThemePreference>);

impl App for UntilDark {
    fn frame(&mut self, _: &mut Ui, window: &mut Window) {
        let theme = window.state().theme;
        // The test may be over.
        let _ = self.0.send(theme);
        if theme == ThemePreference::Dark {
            window.close();
        }
    }
}

#[test]
fn a_window_follows_the_colour_scheme_of_the_portal() {
    let Some(server) = XServer::start() else {
        return;
    };
    let bus = FakeBus::start();
    let options = WindowOptions {
        environment: Environment {
            display: Some(server.display().to_owned()),
            session_bus: Some(bus.address()),
            ..Environment::default()
        },
        ..WindowOptions::new("gitgrs-test", "Portal")
    };
    let (sender, themes) = channel();
    let window = thread::Builder::new()
        .spawn(move || run(options, |_, _| Ok::<_, PlatformError>(UntilDark(sender))))
        .unwrap();
    let mut peer = bus.accept();
    for _ in 0..2 {
        assert_eq!(peer.take_call().member, "AddMatch");
        peer.answer(&Body::new());
    }
    assert_eq!(peer.take_call().member, "ReadAll");
    peer.answer(&Body::new().options(&[]));
    assert_eq!(themes.recv_timeout(PATIENCE), Ok(ThemePreference::Unknown));
    let changed = Signal {
        sender: ANSWERER,
        path: "/org/freedesktop/portal/desktop",
        interface: "org.freedesktop.portal.Settings",
        member: "SettingChanged",
    };
    let dark = Body::new()
        .text("org.freedesktop.appearance")
        .text("color-scheme")
        .variant_number(1);
    peer.signal(changed, &dark);
    while themes.recv_timeout(PATIENCE).unwrap() != ThemePreference::Dark {}
    window.join().unwrap().unwrap();
}
