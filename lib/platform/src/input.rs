//! Turns what the user does into the events of egui.

use crate::{
    clipboard::{Paste, Pasted},
    keyboard::{KeyMeaning, KeyState, Keyboard},
    scale::Scale,
    units::{PixelPosition, point_position},
    window_system::{InputEvent, ScrollDelta},
};
use egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, Vec2,
};
use std::mem::take;

#[cfg(test)]
mod tests;

/// Further than the pointer moves during any click, in points.
const FAR_AWAY: Vec2 = Vec2::splat(10_000.0);

pub(crate) struct Input {
    keyboard: Keyboard,
    modifiers: Modifiers,
    scale: Scale,
    /// Where the pointer is. `None` while it is outside the window.
    pointer: Option<Pos2>,
    /// The buttons that are down.
    held: Vec<PointerButton>,
    events: Vec<Event>,
    /// What to paste after the next frame, which copies something first.
    postponed: Vec<Paste>,
}

impl Input {
    pub(crate) fn new(scale: Scale) -> Self {
        Self {
            keyboard: Keyboard::default(),
            modifiers: Modifiers::NONE,
            scale,
            pointer: None,
            held: Vec::new(),
            events: Vec::new(),
            postponed: Vec::new(),
        }
    }

    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        take(&mut self.events)
    }

    /// Whether the next frame changes what is in the clipboard.
    fn is_copying(&self) -> bool {
        let mut events = self.events.iter();
        events.any(|event| matches!(event, Event::Copy | Event::Cut))
    }

    pub(crate) fn take_postponed(&mut self) -> Vec<Paste> {
        take(&mut self.postponed)
    }

    pub(crate) fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    pub(crate) fn set_scale(&mut self, scale: Scale) {
        self.scale = scale;
    }

    /// Returns what the user wants to paste, if anything.
    pub(crate) fn handle(&mut self, event: InputEvent) -> Option<Paste> {
        match event {
            InputEvent::LayoutsChanged(layouts) => self.keyboard.set_layouts(layouts),
            InputEvent::ModifiersChanged(modifiers) => self.hold_modifiers(modifiers),
            InputEvent::KeyPressed(state) => return self.key_pressed(state),
            InputEvent::KeyReleased(state) => self.key_released(state),
            InputEvent::Composed(event) => self.events.push(Event::Ime(event)),
            InputEvent::Pasted(pasted) => self.pasted(pasted),
            InputEvent::PointerMoved(position) => self.pointer_moved(position),
            InputEvent::PointerLeft => self.pointer_left(),
            InputEvent::ButtonPressed(button) => return self.button_pressed(button),
            InputEvent::ButtonReleased(button) => self.button_released(button),
            InputEvent::ButtonTaken(button) => self.button_taken(button),
            InputEvent::Scrolled(delta) => self.scrolled(delta),
        }
        None
    }

    pub(crate) fn focus_changed(&mut self, is_focused: bool) {
        self.keyboard.forget_sequence();
        self.events.push(Event::WindowFocused(is_focused));
        if is_focused {
            // egui forgets the modifiers when the window loses the focus.
            self.events.push(Event::ModifiersChanged(self.modifiers));
        }
    }

    fn hold_modifiers(&mut self, modifiers: Modifiers) {
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            self.events.push(Event::ModifiersChanged(modifiers));
        }
    }

    fn key_pressed(&mut self, state: KeyState) -> Option<Paste> {
        let meaning = self.keyboard.press(state);
        let modifiers = state.modifiers();
        match meaning.key.and_then(|key| editing_command(key, modifiers)) {
            Some(EditingCommand::Copy) => self.events.push(Event::Copy),
            Some(EditingCommand::Cut) => self.events.push(Event::Cut),
            Some(EditingCommand::Paste) if self.is_copying() => {
                self.postponed.push(Paste::Clipboard);
            }
            Some(EditingCommand::Paste) => return Some(Paste::Clipboard),
            None => {
                self.push_key(&meaning, modifiers, true);
                if !meaning.text.is_empty() {
                    self.events.push(Event::Text(meaning.text));
                }
            }
        }
        None
    }

    fn key_released(&mut self, state: KeyState) {
        let meaning = self.keyboard.release(state);
        self.push_key(&meaning, state.modifiers(), false);
    }

    fn push_key(&mut self, meaning: &KeyMeaning, modifiers: Modifiers, pressed: bool) {
        if let Some(key) = meaning.key {
            self.events.push(Event::Key {
                key,
                physical_key: meaning.physical_key,
                pressed,
                repeat: false, // egui works this out.
                modifiers,
            });
        }
    }

    pub(crate) fn pasted(&mut self, Pasted { paste, text }: Pasted) {
        let text = text.replace("\r\n", "\n");
        if text.is_empty() {
            return;
        }
        self.events.push(match paste {
            Paste::Clipboard => Event::Paste(text),
            Paste::PrimarySelection(pos) => Event::MiddleClickPaste { pos, text },
        });
    }

    fn pointer_moved(&mut self, position: PixelPosition) {
        let position = point_position(position, self.scale);
        if self.pointer != Some(position) {
            self.pointer = Some(position);
            self.events.push(Event::PointerMoved(position));
        }
    }

    /// A drag goes on outside the window until the button goes up.
    fn pointer_left(&mut self) {
        if self.held.is_empty() {
            self.pointer = None;
            self.events.push(Event::PointerGone);
        }
    }

    fn scrolled(&mut self, delta: ScrollDelta) {
        let (unit, delta) = match delta {
            ScrollDelta::Steps(steps) => (MouseWheelUnit::Line, steps),
            ScrollDelta::Points(points) => (MouseWheelUnit::Point, points),
        };
        self.events.push(Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: self.modifiers,
        });
    }

    fn button_pressed(&mut self, button: PointerButton) -> Option<Paste> {
        self.held.push(button);
        self.push_button(button, true);
        let position = self.pointer.filter(|_| button == PointerButton::Middle)?;
        Some(Paste::PrimarySelection(position))
    }

    fn button_released(&mut self, button: PointerButton) {
        self.held.retain(|held| *held != button);
        self.push_button(button, false);
    }

    /// To egui, a press that ends near where it began is a click, unless the pointer was
    /// further away meanwhile. It is back before anything that is dragged follows it.
    fn button_taken(&mut self, button: PointerButton) {
        if let Some(position) = self.pointer {
            let away = position + FAR_AWAY;
            let detour = [away, position].map(Event::PointerMoved);
            self.events.extend(detour);
        }
        self.button_released(button);
    }

    /// The window manager took the drag over, and will not say when the button goes up.
    pub(crate) fn pointer_taken(&mut self) {
        for button in take(&mut self.held) {
            self.push_button(button, false);
        }
    }

    fn push_button(&mut self, button: PointerButton, pressed: bool) {
        if let Some(pos) = self.pointer {
            self.events.push(Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: self.modifiers,
            });
        }
    }
}

enum EditingCommand {
    Copy,
    Cut,
    Paste,
}

/// The shortcuts of the clipboard, which are events of their own to egui.
fn editing_command(key: Key, modifiers: Modifiers) -> Option<EditingCommand> {
    let is_control = modifiers == Modifiers::CTRL | Modifiers::COMMAND;
    let is_shift = modifiers == Modifiers::SHIFT;
    match key {
        Key::Copy => Some(EditingCommand::Copy),
        Key::Cut => Some(EditingCommand::Cut),
        Key::Paste => Some(EditingCommand::Paste),
        Key::C | Key::Insert if is_control => Some(EditingCommand::Copy),
        Key::X if is_control => Some(EditingCommand::Cut),
        Key::V if is_control => Some(EditingCommand::Paste),
        Key::Delete if is_shift => Some(EditingCommand::Cut),
        Key::Insert if is_shift => Some(EditingCommand::Paste),
        _ => None,
    }
}
