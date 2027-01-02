use super::Scroll;
use crate::window_system::ScrollDelta;
use egui::vec2;
use pretty_assertions::assert_eq;
use wayland_client::{
    WEnum,
    protocol::wl_pointer::{Axis, Event},
};

const VERTICAL: WEnum<Axis> = WEnum::Value(Axis::VerticalScroll);
const HORIZONTAL: WEnum<Axis> = WEnum::Value(Axis::HorizontalScroll);

fn finish<const COUNT: usize>(events: [Event; COUNT]) -> Option<ScrollDelta> {
    let mut scroll = Scroll::default();
    events.iter().for_each(|event| scroll.take(event));
    let delta = scroll.finish();
    assert_eq!(scroll.finish(), None, "the next frame begins with nothing");
    delta
}

fn length(axis: WEnum<Axis>, value: f64) -> Event {
    Event::Axis {
        time: 0,
        axis,
        value,
    }
}

/// Compositors from before version 8 tell whole steps alone.
#[test]
fn a_step_counts_without_its_parts() {
    let step = Event::AxisDiscrete {
        axis: HORIZONTAL,
        discrete: -1,
    };
    assert_eq!(
        finish([length(HORIZONTAL, -15.0), step]),
        Some(ScrollDelta::Steps(vec2(1.0, 0.0))),
    );
}

#[test]
fn parts_of_one_frame_add_up() {
    let half = || Event::AxisValue120 {
        axis: VERTICAL,
        value120: 60,
    };
    assert_eq!(
        finish([half(), half()]),
        Some(ScrollDelta::Steps(vec2(0.0, -1.0))),
    );
}

#[test]
fn an_axis_from_a_later_version_scrolls_nothing() {
    assert_eq!(finish([length(WEnum::Unknown(7), 10.0)]), None);
}
