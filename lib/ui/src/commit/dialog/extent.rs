//! The size of the dialog, which the user can change.

use crate::{env::Env, widget::dragged_by};
use egui::{CursorIcon, Id, Rect, Sense, Stroke, Ui, Vec2, vec2};
use gitgrs_settings::CommitState;
use std::sync::LazyLock;

const SMALLEST: Vec2 = vec2(520.0, 420.0);
/// What is left free around the dialog, together with its frame and its title.
const SURROUNDINGS: Vec2 = vec2(80.0, 130.0);
/// How high the message is at least.
const LOWEST_MESSAGE: f32 = 80.0;
/// The space around the content of a dialog, where the grip is.
const MARGIN: f32 = 18.0;

static GRIP: LazyLock<Id> = LazyLock::new(|| Id::unique("size of the commit dialog"));

/// Keeps the dialog at the size that the user has chosen, by giving the message whatever the
/// rest leaves.
#[derive(Default)]
pub(super) struct Extent {
    /// The height of everything but the message, in the last frame.
    rest: f32,
}

/// The largest size up to `wanted` that fits into the window.
fn fitting(wanted: Vec2, window: Vec2) -> Vec2 {
    wanted
        .min((window - SURROUNDINGS).max(SMALLEST))
        .max(SMALLEST)
}

fn size(ui: &Ui, state: &CommitState) -> Vec2 {
    let wanted = vec2(state.width, state.height);
    fitting(wanted, ui.ctx().content_rect().size())
}

impl Extent {
    /// Make the dialog as wide as it has to be. Returns the height for the message.
    pub(super) fn begin(&self, ui: &mut Ui, env: &Env<'_>) -> f32 {
        let size = size(ui, &env.files.commit.get());
        ui.set_width(size.x);
        if ui.is_sizing_pass() {
            // The rest is measured first, before anything can be seen.
            return LOWEST_MESSAGE;
        }
        (size.y - self.rest).max(LOWEST_MESSAGE)
    }

    /// Note how much the rest has taken up beside a message of this height, and let the user
    /// drag the corner.
    pub(super) fn end(&mut self, ui: &mut Ui, message: f32, env: &Env<'_>) {
        let content = ui.min_rect();
        let rest = content.height() - message;
        if ui.is_sizing_pass() {
            self.rest = rest;
            // The dialog is put into the middle by the size that it has now.
            let height = size(ui, &env.files.commit.get()).y;
            let used = content.height() + ui.spacing().item_spacing.y;
            ui.add_space((height - used).max(0.0));
            return;
        }
        if (rest - self.rest).abs() > 0.5 {
            self.rest = rest;
            // Nobody is to see the buttons at a place where they do not stay.
            ui.ctx()
                .request_discard("the message takes up what the rest leaves");
        }
        let corner = Rect::from_min_size(content.right_bottom(), Vec2::splat(MARGIN));
        let grip = ui.interact(corner, *GRIP, Sense::DRAG);
        let grip = grip.on_hover_cursor(CursorIcon::ResizeNwSe);
        let ink = if grip.hovered() || grip.dragged() {
            env.theme.ink.text
        } else {
            env.theme.ink.dim
        };
        for distance in [5.0, 9.0] {
            let end = corner.right_bottom() - Vec2::splat(4.0);
            let line = [end - vec2(distance, 0.0), end - vec2(0.0, distance)];
            ui.painter().line_segment(line, Stroke::new(1.0, ink));
        }
        // The dialog stays in the middle, so that each side moves by half of the change.
        let change = dragged_by(&grip) * 2.0;
        if change != Vec2::ZERO {
            let before = size(ui, &env.files.commit.get());
            let after = fitting(before + change, ui.ctx().content_rect().size());
            env.files.commit.update(move |state| {
                state.width = after.x;
                state.height = after.y;
            });
        }
    }
}

#[cfg(test)]
mod tests;
