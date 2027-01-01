//! Where the keys go, and how the user sees that.

use crate::theme::Theme;
use egui::{Event, FocusDirection, Id, Key, Modifiers, Popup, Rect, Stroke, StrokeKind, Ui};
use std::sync::LazyLock;

/// Where it is kept whether the user goes around the window with the keyboard rather than the
/// pointer.
static HAS_KEYBOARD_USER: LazyLock<Id> = LazyLock::new(|| Id::unique("has keyboard user"));

/// Whether a key leads from one thing in the window to another.
fn is_navigation(key: Key) -> bool {
    matches!(
        key,
        Key::Tab
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End,
    )
}

/// Find out whether [`outline_area`] has to show where the keys go.
pub(crate) fn notice_keyboard(ui: &Ui) {
    let latest = ui.input(|input| {
        let mut events = input.events.iter().rev();
        events.find_map(|event| match event {
            Event::Key { key, pressed, .. } if *pressed && is_navigation(*key) => Some(true),
            Event::PointerButton { pressed: true, .. } => Some(false),
            _ => None,
        })
    });
    if let Some(has_user) = latest {
        ui.data_mut(|data| data.insert_temp(*HAS_KEYBOARD_USER, has_user));
    }
}

/// Show that the keys go to something as large as a list. Who has just clicked on it knows.
pub(crate) fn outline_area(ui: &Ui, rect: Rect, id: Id, theme: &Theme) {
    let has_user = ui.data(|data| data.get_temp(*HAS_KEYBOARD_USER).unwrap_or_default());
    if has_user && ui.memory(|memory| memory.has_focus(id)) {
        let stroke = Stroke::new(1.5, theme.ink.link);
        let painter = ui.painter_at(rect);
        painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
    }
}

/// Have the keys that move in a list go to this one if nothing else has the focus.
pub(crate) fn claim_keys(ui: &Ui, list: Id) {
    let is_free = ui.memory(|memory| memory.focused().is_none());
    if !is_free || Popup::is_any_open(ui.ctx()) {
        return;
    }
    let is_wanted = |event: &Event| {
        let Event::Key {
            key,
            pressed: true,
            modifiers: Modifiers::NONE,
            ..
        } = event
        else {
            return false;
        };
        let is_sideways = matches!(key, Key::Tab | Key::ArrowLeft | Key::ArrowRight);
        is_navigation(*key) && !is_sideways
    };
    if ui.input(|input| input.events.iter().any(is_wanted)) {
        ui.memory_mut(|memory| {
            memory.request_focus(list);
            // egui has seen the key already, and would go on from the list to what is above it.
            memory.move_focus(FocusDirection::None);
        });
    }
}

#[cfg(test)]
mod tests;
