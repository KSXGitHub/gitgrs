use super::SettingsWatch;
use crate::{
    appearance::{ColorScheme, PortalSettings},
    dbus::{Body, Value, fake::FakeBus},
    handle::WindowHandle,
};
use pretty_assertions::assert_eq;
use rustix::event::{PollFd, PollFlags, Timespec, poll};

fn text(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn pair(key: &str, value: Value) -> Value {
    Value::Structure(vec![text(key), value])
}

fn change(namespace: &str, key: &str, value: Value) -> [Value; 3] {
    [text(namespace), text(key), value]
}

#[test]
fn every_setting_that_matters_is_read() {
    let appearance = Value::Array(vec![
        pair("contrast", Value::U32(0)),
        pair("color-scheme", Value::U32(1)),
    ]);
    let interface = Value::Array(vec![
        pair("cursor-size", Value::OtherNumber),
        pair("enable-animations", Value::Boolean(false)),
        pair("font-name", text("Cantarell 11")),
        pair("monospace-font-name", text("Source Code Pro 10")),
    ]);
    let namespaces = Value::Array(vec![
        pair("org.freedesktop.appearance", appearance),
        pair("org.gnome.desktop.interface", interface),
    ]);
    let mut settings = PortalSettings::default();
    settings.read_all(&[namespaces]);
    let expected = PortalSettings {
        color_scheme: Some(ColorScheme::PreferDark),
        enable_animations: Some(false),
        font_name: Some("Cantarell 11".to_owned()),
        monospace_font_name: Some("Source Code Pro 10".to_owned()),
    };
    assert_eq!(settings, expected);
}

#[test]
fn a_change_replaces_one_setting() {
    let mut settings = PortalSettings::default();
    let scheme = |number| {
        change(
            "org.freedesktop.appearance",
            "color-scheme",
            Value::U32(number),
        )
    };
    for (number, expected) in [
        (1, ColorScheme::PreferDark),
        (2, ColorScheme::PreferLight),
        (0, ColorScheme::NoPreference),
        (7, ColorScheme::NoPreference),
    ] {
        assert!(settings.read_change(&scheme(number)));
        assert_eq!(settings.color_scheme, Some(expected), "{number}");
    }
}

#[test]
fn a_change_of_something_else_does_not_matter() {
    let mut settings = PortalSettings::default();
    for values in [
        &change("org.gnome.desktop.interface", "clock-format", text("24h"))[..],
        &change("org.gnome.desktop.sound", "font-name", text("Cantarell 11")),
        &change("org.freedesktop.appearance", "color-scheme", text("dark")),
        &[text("org.freedesktop.appearance")],
        &[],
    ] {
        assert!(!settings.read_change(values), "{values:?}");
    }
    assert_eq!(settings, PortalSettings::default());
}

/// Wait for the thread, which answers in its own time.
fn next_settings(handle: &WindowHandle) -> PortalSettings {
    let patience = Timespec {
        tv_sec: 10,
        tv_nsec: 0,
    };
    let mut source = [PollFd::new(handle, PollFlags::IN)];
    assert_eq!(poll(&mut source, Some(&patience)), Ok(1));
    handle.take_news().portal_settings.unwrap()
}

#[test]
fn the_window_is_told_of_every_change_until_it_is_gone() {
    let bus = FakeBus::start();
    let handle = WindowHandle::new().unwrap();
    let watch = SettingsWatch::start(bus.address(), handle.clone()).unwrap();
    let mut peer = bus.accept();
    assert_eq!(peer.take_call().member, "AddMatch");
    peer.answer(&Body::new());
    let call = peer.take_call();
    assert_eq!(call.member, "ReadAll");
    let namespaces = ["org.freedesktop.appearance", "org.gnome.desktop.interface"];
    assert_eq!(call.values, [Value::Array(namespaces.map(text).to_vec())]);
    peer.answer(&Body::new().options(&[]));
    assert_eq!(next_settings(&handle), PortalSettings::default());

    let mut change = |namespace: &str, key: &str, number| {
        let body = Body::new().text(namespace).text(key).variant_number(number);
        peer.signal("/path", super::INTERFACE, "SettingChanged", &body);
    };
    change("org.freedesktop.appearance", "contrast", 1);
    change("org.freedesktop.appearance", "color-scheme", 1);
    let scheme = next_settings(&handle).color_scheme;
    assert_eq!(scheme, Some(ColorScheme::PreferDark));

    drop(watch);
    peer.wait_for_end();
}
