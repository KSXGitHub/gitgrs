use super::{
    check_picture,
    compositor::{Behaviour, Compositor},
    open_scene, start,
};
use crate::probe::{Beginning, TestWindow};
use egui::vec2;
use gitgrs_platform::{Environment, Scale, WindowOptions};
use pretty_assertions::assert_eq;

fn start_at(scale: u32, missing: &[&'static str]) -> Compositor {
    Compositor::start(Behaviour {
        scale,
        missing: missing.to_vec(),
        ..Behaviour::default()
    })
}

#[test]
fn a_fraction_of_a_scale_is_painted_pixel_by_pixel() {
    for (parts, scale, size) in [(150, 1.25, (500, 375)), (180, 1.5, (600, 450))] {
        let compositor = start_at(parts, &[]);
        let window = open_scene(&compositor, compositor.options("Fraction"));
        check_picture(&compositor, size, 0, scale);
        compositor.act(|state| {
            let description = &state.window().description;
            assert_eq!(description.destination, Some((400, 300)));
            assert_eq!(description.buffer_scale, 1);
        });
        window.close();
    }
}

/// The content would jump otherwise.
#[test]
fn the_first_frame_has_the_scale_of_the_compositor() {
    let compositor = start_at(180, &[]);
    let window = TestWindow::start(compositor.options("First"), Beginning::default());
    let report = window.wait_for("the first frame", |_| true);
    assert_eq!(report.state.scale, Scale::new(1.5).unwrap());
    window.close();
}

#[test]
fn a_window_follows_a_change_of_the_scale() {
    let compositor = start();
    let window = open_scene(&compositor, compositor.options("Change"));
    check_picture(&compositor, (400, 300), 0, 1.0);
    for (parts, scale, size) in [(180, 1.5, (600, 450)), (240, 2.0, (800, 600))] {
        compositor.act(|state| {
            state
                .window()
                .fraction
                .as_ref()
                .unwrap()
                .preferred_scale(parts)
        });
        check_picture(&compositor, size, 0, scale);
        let report = window.wait_for("the scale", |report| {
            report.state.scale == Scale::new(scale).unwrap()
        });
        assert_eq!(report.state.size, vec2(400.0, 300.0));
    }
    window.close();
}

/// Each of the two protocols is of no use without the other.
#[test]
fn a_compositor_without_fractions_gets_a_whole_scale() {
    for missing in ["wp_fractional_scale_manager_v1", "wp_viewporter"] {
        let compositor = start_at(180, &[missing]);
        let window = open_scene(&compositor, compositor.options("Whole"));
        compositor.act(|state| {
            let surface = state.window().surface.clone();
            surface.preferred_buffer_scale(2);
        });
        check_picture(&compositor, (800, 600), 0, 2.0);
        compositor.act(|state| {
            let description = &state.window().description;
            assert_eq!(
                (description.buffer_scale, description.destination),
                (2, None),
            );
        });
        window.close();
    }
}

#[test]
fn the_scale_of_the_user_wins_over_the_one_of_the_compositor() {
    let compositor = start_at(240, &[]);
    let options = compositor.options("Chosen");
    let options = WindowOptions {
        environment: Environment {
            scale: Scale::new(1.5),
            ..options.environment
        },
        ..options
    };
    let window = open_scene(&compositor, options);
    check_picture(&compositor, (600, 450), 0, 1.5);
    compositor.act(|state| {
        assert_eq!(state.window().description.destination, Some((300, 225)));
    });
    window.close();
}
