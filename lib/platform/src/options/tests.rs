use super::{Environment, input_method};
use crate::{pointer_theme::PointerTheme, scale::Scale};
use pretty_assertions::assert_eq;
use std::path::PathBuf;

fn environment<const COUNT: usize>(variables: [(&str, &str); COUNT]) -> Environment {
    Environment::new(|name| {
        let (_, value) = variables.iter().find(|(variable, _)| *variable == name)?;
        Some((*value).to_owned())
    })
}

#[test]
fn every_variable_is_read() {
    let environment = environment([
        ("DISPLAY", ":1"),
        ("WAYLAND_DISPLAY", "wayland-1"),
        ("XMODIFIERS", "@im=ibus"),
        ("GITGRS_SCALE", "1.25"),
        ("DBUS_SESSION_BUS_ADDRESS", "unix:abstract=bus"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("XDG_ACTIVATION_TOKEN", "token"),
        ("XCURSOR_THEME", "Breeze"),
        ("XCURSOR_SIZE", "32"),
    ]);
    let expected = Environment {
        display: Some(":1".to_owned()),
        wayland_socket: Some(PathBuf::from("/run/user/1000/wayland-1")),
        input_method: Some("ibus".to_owned()),
        scale: Scale::new(1.25),
        session_bus: Some("unix:abstract=bus".to_owned()),
        activation_token: Some("token".to_owned()),
        pointer_theme: PointerTheme {
            name: Some("Breeze".to_owned()),
            size: Some(32),
        },
        prefers_wayland: false,
    };
    assert_eq!(environment, expected);
}

#[test]
fn the_session_bus_is_looked_for_in_the_runtime_directory() {
    let environment = environment([("XDG_RUNTIME_DIR", "/run/user/1000")]);
    assert_eq!(
        environment.session_bus.unwrap(),
        "unix:path=/run/user/1000/bus",
    );
}

#[test]
fn a_compositor_is_named_by_a_path_or_within_the_runtime_directory() {
    let whole = environment([("WAYLAND_DISPLAY", "/tmp/socket")]);
    assert_eq!(whole.wayland_socket, Some(PathBuf::from("/tmp/socket")));
    let nowhere = environment([("WAYLAND_DISPLAY", "wayland-0")]);
    assert_eq!(nowhere.wayland_socket, None);
}

#[test]
fn nothing_and_nonsense_are_absent() {
    assert_eq!(environment([]), Environment::default());
    assert_eq!(environment([("GITGRS_SCALE", "large")]).scale, None);
}

#[test]
fn the_input_method_is_found_among_other_modifiers() {
    assert_eq!(input_method("@im=fcitx").unwrap(), "fcitx");
    assert_eq!(input_method("@foo=bar@im=uim@x=y").unwrap(), "uim");
    for modifiers in ["", "@im=", "@im=none", "ibus"] {
        assert_eq!(input_method(modifiers), None, "{modifiers:?}");
    }
}
