use super::{Environment, input_method};
use crate::scale::Scale;
use pretty_assertions::assert_eq;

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
        ("XMODIFIERS", "@im=ibus"),
        ("GITGRS_SCALE", "1.25"),
        ("DBUS_SESSION_BUS_ADDRESS", "unix:abstract=bus"),
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
    ]);
    let expected = Environment {
        display: Some(":1".to_owned()),
        input_method: Some("ibus".to_owned()),
        scale: Scale::new(1.25),
        session_bus: Some("unix:abstract=bus".to_owned()),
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
