use super::{States, has_window_menu};
use pretty_assertions::assert_eq;
use wayland_protocols::xdg::shell::client::xdg_toplevel::{State, WmCapabilities};

fn array(numbers: impl IntoIterator<Item = u32>) -> Vec<u8> {
    numbers.into_iter().flat_map(u32::to_ne_bytes).collect()
}

#[test]
fn each_state_is_read_and_others_are_ignored() {
    let all = [State::Maximized, State::Activated, State::Suspended];
    let mut bytes = array(all.map(u32::from).into_iter().chain([9999]));
    bytes.push(1);
    let states = States::parse(&bytes);
    assert!(states.is_maximized && states.is_active && states.is_suspended);
    assert_eq!(States::parse(&[]), States::default());
}

#[test]
fn a_window_that_fills_a_given_place_does_not_float() {
    assert!(States::default().is_floating());
    for state in [
        State::Maximized,
        State::Fullscreen,
        State::TiledLeft,
        State::TiledRight,
        State::TiledTop,
        State::TiledBottom,
    ] {
        assert!(
            !States::parse(&array([state.into()])).is_floating(),
            "{state:?}",
        );
    }
    let states = [State::Activated, State::Suspended, State::Resizing];
    assert!(States::parse(&array(states.map(u32::from))).is_floating());
}

#[test]
fn the_window_menu_is_one_of_the_capabilities() {
    let maximize = WmCapabilities::Maximize.into();
    assert!(has_window_menu(&array([
        maximize,
        WmCapabilities::WindowMenu.into()
    ])));
    assert!(!has_window_menu(&array([maximize])));
}
