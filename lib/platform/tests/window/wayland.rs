//! A window on a Wayland compositor that the tests play themselves.

mod clipboard;
mod compositor;
mod desktop;
mod devices;
mod ime;
mod keyboard;
mod picture;
mod pointer;
mod portal;
mod scale;
mod toplevel;
mod touch;
mod trouble;

use super::{
    presentation::{draw_scene, expected_picture, step},
    probe::{Beginning, TestWindow},
};
use compositor::{Behaviour, Compositor};
use egui::{Vec2, util::IdTypeMap, vec2};
use gitgrs_platform::WindowOptions;

/// Open a window, wait until it is shown, and give it the focus.
fn open_with(compositor: &Compositor, options: WindowOptions, beginning: Beginning) -> TestWindow {
    let window = TestWindow::start(options, beginning);
    compositor.wait_for("picture of a window", |state| {
        let window = state.surfaces.iter().find(|one| one.toplevel.is_some())?;
        (window.shown.count > 0).then_some(())
    });
    if compositor.act(|state| state.devices.keyboard.is_some()) {
        compositor.act(|state| state.focus(true));
        window.wait_for("the focus", |report| report.state.is_focused);
    }
    window
}

fn open(compositor: &Compositor) -> TestWindow {
    open_with(
        compositor,
        compositor.options("Window"),
        Beginning::default(),
    )
}

/// Open a window with something to look at, in the place of the field.
fn open_scene(compositor: &Compositor, options: WindowOptions) -> TestWindow {
    let beginning = Beginning {
        scene: Some(draw_scene),
        ..Beginning::default()
    };
    open_with(compositor, options, beginning)
}

fn show_step(window: &TestWindow, number: u8) {
    window
        .context
        .data_mut(|data: &mut IdTypeMap| data.insert_temp(step(), number));
    window.handle.wake();
}

/// Wait until the compositor shows a step of the scene in so many pixels.
fn check_picture(compositor: &Compositor, (width, height): (u16, u16), number: u8, scale: f32) {
    let size: Vec2 = vec2(width.into(), height.into());
    let expected = expected_picture(size, number, scale);
    compositor.wait_for(&format!("step {number} at {size}"), |state| {
        let shown = &state.window().shown;
        let has_size = (shown.width, shown.height) == (width.into(), height.into());
        (has_size && shown.pixels == expected).then_some(())
    });
}

fn start() -> Compositor {
    Compositor::start(Behaviour::default())
}
