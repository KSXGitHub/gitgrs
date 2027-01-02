use super::{Offer, offers};
use crate::options::Environment;
use pretty_assertions::assert_eq;
use std::path::{Path, PathBuf};

const SOCKET: &str = "/run/user/1000/wayland-0";

fn environment(has_x11: bool, has_wayland: bool, prefers_wayland: bool) -> Environment {
    Environment {
        display: has_x11.then(|| ":0".to_owned()),
        wayland_socket: has_wayland.then(|| PathBuf::from(SOCKET)),
        prefers_wayland,
        ..Environment::default()
    }
}

#[test]
fn x11_comes_first_unless_the_user_prefers_wayland() {
    let wayland = Offer::Wayland(Path::new(SOCKET));
    let undecided = environment(true, true, false);
    assert_eq!(offers(&undecided), [Offer::X11, wayland]);
    let decided = environment(true, true, true);
    assert_eq!(offers(&decided), [wayland, Offer::X11]);
}

#[test]
fn the_only_window_system_is_taken_whatever_the_user_prefers() {
    let wayland = Offer::Wayland(Path::new(SOCKET));
    for prefers_wayland in [false, true] {
        let has_wayland = environment(false, true, prefers_wayland);
        assert_eq!(offers(&has_wayland), [wayland]);
        let has_x11 = environment(true, false, prefers_wayland);
        assert_eq!(offers(&has_x11), [Offer::X11]);
        assert_eq!(offers(&environment(false, false, prefers_wayland)), []);
    }
}
