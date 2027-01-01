//! Turns the events of X into those of egui.

use crate::{
    devices::{scroll_axes, valuators},
    keyboard::{KeyMeaning, KeyState, Keyboard, modifiers},
    scale::Scale,
    scroll::{ScrollDelta, SmoothScroll, step_of_button},
    units::point_position,
};
use egui::{
    Event, ImeEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2,
    TouchPhase, Vec2,
};
use kbvm::{ModifierMask, lookup::LookupTable};
use std::mem::take;
use x11rb::protocol::{
    xinput::{DeviceChangedEvent, MotionEvent},
    xkb::StateNotifyEvent,
    xproto::{ButtonPressEvent, KeyPressEvent, Timestamp},
};

#[cfg(test)]
mod tests;

/// Where a text that the user wants to paste comes from and goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Paste {
    /// The clipboard, into what has the focus.
    Clipboard,
    /// The text that is selected anywhere, to where the middle button went down.
    PrimarySelection(Pos2),
}

pub(crate) struct Input {
    keyboard: Keyboard,
    scroll: SmoothScroll,
    /// When the pointer last reported scrolling by itself. The server repeats such a
    /// motion as a press of the buttons 4 to 7 at the same time.
    last_smooth_scroll: Option<Timestamp>,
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
    pub(crate) fn new(layouts: LookupTable, scroll: SmoothScroll, scale: Scale) -> Self {
        Self {
            keyboard: Keyboard::new(layouts),
            scroll,
            last_smooth_scroll: None,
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

    pub(crate) fn set_layouts(&mut self, layouts: LookupTable) {
        self.keyboard.set_layouts(layouts);
    }

    pub(crate) fn focus_changed(&mut self, is_focused: bool) {
        self.keyboard.forget_sequence();
        self.events.push(Event::WindowFocused(is_focused));
        if is_focused {
            // egui forgets the modifiers when the window loses the focus.
            self.events.push(Event::ModifiersChanged(self.modifiers));
        }
    }

    pub(crate) fn modifiers_changed(&mut self, event: &StateNotifyEvent) {
        let mask = ModifierMask(u32::from(u16::from(event.mods)));
        self.hold_modifiers(modifiers(mask));
    }

    fn hold_modifiers(&mut self, modifiers: Modifiers) {
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            self.events.push(Event::ModifiersChanged(modifiers));
        }
    }

    pub(crate) fn key_pressed(&mut self, event: &KeyPressEvent) -> Option<Paste> {
        let state = KeyState::new(event.detail, event.state);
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

    pub(crate) fn key_released(&mut self, event: &KeyPressEvent) {
        let state = KeyState::new(event.detail, event.state);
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

    pub(crate) fn composed(&mut self, event: ImeEvent) {
        self.events.push(Event::Ime(event));
    }

    pub(crate) fn pasted(&mut self, paste: Paste, text: String) {
        let text = text.replace("\r\n", "\n");
        if text.is_empty() {
            return;
        }
        self.events.push(match paste {
            Paste::Clipboard => Event::Paste(text),
            Paste::PrimarySelection(pos) => Event::MiddleClickPaste { pos, text },
        });
    }

    pub(crate) fn pointer_moved(&mut self, pixel: (i16, i16)) {
        let position = point_position(pixel, self.scale);
        if self.pointer != Some(position) {
            self.pointer = Some(position);
            self.events.push(Event::PointerMoved(position));
        }
    }

    /// The pointer came into the window, and may have scrolled elsewhere.
    pub(crate) fn pointer_entered(&mut self, pixel: (i16, i16), scroll: SmoothScroll) {
        self.scroll = scroll;
        self.pointer_moved(pixel);
    }

    /// A drag goes on outside the window until the button goes up.
    pub(crate) fn pointer_left(&mut self) {
        if self.held.is_empty() {
            self.pointer = None;
            self.events.push(Event::PointerGone);
        }
    }

    /// Take a motion of XInput, which tells how far the pointer scrolled.
    pub(crate) fn pointer_motion(&mut self, event: &MotionEvent) {
        let pixel = |coordinate: i32| (coordinate >> 16) as i16;
        self.pointer_moved((pixel(event.event_x), pixel(event.event_y)));
        if let Some(delta) = self.scroll.scroll(valuators(event)) {
            self.last_smooth_scroll = Some(event.time);
            let (unit, delta) = match delta {
                ScrollDelta::Steps(steps) => (MouseWheelUnit::Line, steps),
                ScrollDelta::Points(points) => (MouseWheelUnit::Point, points),
            };
            self.push_scroll(unit, delta);
        }
    }

    pub(crate) fn pointer_replaced(&mut self, event: &DeviceChangedEvent) {
        self.scroll = SmoothScroll::new(scroll_axes(&event.classes));
    }

    fn push_scroll(&mut self, unit: MouseWheelUnit, delta: Vec2) {
        self.events.push(Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: self.modifiers,
        });
    }

    pub(crate) fn button_pressed(&mut self, event: &ButtonPressEvent) -> Option<Paste> {
        self.pointer_moved((event.event_x, event.event_y));
        self.hold_modifiers(KeyState::new(event.detail, event.state).modifiers());
        if let Some(step) = step_of_button(event.detail) {
            if self.last_smooth_scroll != Some(event.time) {
                self.push_scroll(MouseWheelUnit::Line, step);
            }
            return None;
        }
        let button = pointer_button(event.detail)?;
        self.held.push(button);
        self.push_button(button, true);
        let position = self.pointer.filter(|_| button == PointerButton::Middle)?;
        Some(Paste::PrimarySelection(position))
    }

    pub(crate) fn button_released(&mut self, event: &ButtonPressEvent) {
        self.pointer_moved((event.event_x, event.event_y));
        if let Some(button) = pointer_button(event.detail) {
            self.held.retain(|held| *held != button);
            self.push_button(button, false);
        }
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

fn pointer_button(button: u8) -> Option<PointerButton> {
    Some(match button {
        1 => PointerButton::Primary,
        2 => PointerButton::Middle,
        3 => PointerButton::Secondary,
        8 => PointerButton::Extra1,
        9 => PointerButton::Extra2,
        _ => return None,
    })
}
