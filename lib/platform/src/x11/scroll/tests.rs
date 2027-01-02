use super::{Direction, ScrollAxis, SmoothScroll, step_of_button};
use crate::window_system::ScrollDelta;
use egui::vec2;
use pretty_assertions::assert_eq;

const VERTICAL: u16 = 3;
const HORIZONTAL: u16 = 2;

fn axis(number: u16, direction: Direction, increment: f64) -> ScrollAxis {
    ScrollAxis {
        number,
        direction,
        increment,
        value: Some(1000.0),
    }
}

fn pointer() -> SmoothScroll {
    SmoothScroll::new(vec![
        axis(VERTICAL, Direction::Vertical, 120.0),
        axis(HORIZONTAL, Direction::Horizontal, 120.0),
    ])
}

#[test]
fn a_notch_of_the_wheel_is_a_whole_step() {
    let mut pointer = pointer();
    let down = pointer.scroll([(VERTICAL, 1120.0)]);
    assert_eq!(down, Some(ScrollDelta::Steps(vec2(0.0, -1.0))));
    let up = pointer.scroll([(VERTICAL, 880.0)]);
    assert_eq!(up, Some(ScrollDelta::Steps(vec2(0.0, 2.0))));
    let right = pointer.scroll([(HORIZONTAL, 1120.0)]);
    assert_eq!(right, Some(ScrollDelta::Steps(vec2(-1.0, 0.0))));
}

#[test]
fn a_part_of_a_step_is_measured_in_points() {
    let delta = pointer().scroll([(VERTICAL, 1030.0), (HORIZONTAL, 940.0)]);
    assert_eq!(delta, Some(ScrollDelta::Points(vec2(20.0, -10.0))));
}

#[test]
fn a_motion_that_scrolls_nothing_reports_nothing() {
    let mut pointer = pointer();
    assert_eq!(pointer.scroll([(0, 5.0), (1, 7.0)]), None);
    assert_eq!(pointer.scroll([(VERTICAL, 1000.0)]), None);
}

#[test]
fn a_wheel_that_counts_backwards_scrolls_the_other_way() {
    let mut pointer = SmoothScroll::new(vec![axis(VERTICAL, Direction::Vertical, -1.0)]);
    let delta = pointer.scroll([(VERTICAL, 1001.0)]);
    assert_eq!(delta, Some(ScrollDelta::Steps(vec2(0.0, 1.0))));
}

#[test]
fn the_first_value_of_an_axis_that_had_none_scrolls_nothing() {
    let mut pointer = SmoothScroll::new(vec![ScrollAxis {
        value: None,
        ..axis(VERTICAL, Direction::Vertical, 1.0)
    }]);
    assert_eq!(pointer.scroll([(VERTICAL, 70.0)]), None);
    let delta = pointer.scroll([(VERTICAL, 71.0)]);
    assert_eq!(delta, Some(ScrollDelta::Steps(vec2(0.0, -1.0))));
}

#[test]
fn an_increment_of_zero_scrolls_nothing() {
    let mut pointer = SmoothScroll::new(vec![axis(VERTICAL, Direction::Vertical, 0.0)]);
    assert_eq!(pointer.scroll([(VERTICAL, 1001.0)]), None);
}

#[test]
fn the_wheel_buttons_move_the_content_against_the_wheel() {
    assert_eq!(step_of_button(4), Some(vec2(0.0, 1.0)));
    assert_eq!(step_of_button(5), Some(vec2(0.0, -1.0)));
    assert_eq!(step_of_button(6), Some(vec2(1.0, 0.0)));
    assert_eq!(step_of_button(7), Some(vec2(-1.0, 0.0)));
    assert_eq!([1, 2, 3, 8, 9].map(step_of_button), [None; 5]);
}
