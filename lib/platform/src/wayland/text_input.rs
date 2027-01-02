//! The input method, which composes text from several keys.

use super::{State, scale::LogicalRect};
use crate::window_system::InputEvent;
use composition::Composition;
use egui::ImeEvent;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3::ZwpTextInputManagerV3,
    zwp_text_input_v3::{self, ZwpTextInputV3},
};

mod composition;

/// What the compositor calls the text input of a seat.
pub(super) struct TextInput {
    input: ZwpTextInputV3,
    /// Whether this window has the focus of the input method.
    is_entered: bool,
    /// Where the text cursor is. `None` while nothing takes text.
    cursor: Option<LogicalRect>,
    /// Whether the input method has been told that something takes text.
    is_enabled: bool,
    composition: Composition,
}

impl TextInput {
    pub(super) fn new(input: ZwpTextInputV3) -> Self {
        Self {
            input,
            is_entered: false,
            cursor: None,
            is_enabled: false,
            composition: Composition::default(),
        }
    }

    pub(super) fn destroy(&self) {
        self.input.destroy();
    }

    /// Tell where the text cursor is, or that nothing takes text.
    pub(super) fn set_cursor(&mut self, cursor: Option<LogicalRect>) {
        let has_moved = cursor != self.cursor;
        self.cursor = cursor;
        if !self.engage() && self.is_enabled && has_moved {
            self.send_cursor();
            self.input.commit();
        }
    }

    /// Tell the input method whether a text field of this window has the focus. Returns
    /// whether that was news.
    fn engage(&mut self) -> bool {
        let wants_text = self.is_entered && self.cursor.is_some();
        if wants_text == self.is_enabled {
            return false;
        }
        self.is_enabled = wants_text;
        self.composition.forget_written();
        match wants_text {
            true => self.enable(),
            false if self.is_entered => {
                self.input.disable();
                self.input.commit();
            }
            // The protocol takes a window that was left for one without a text field.
            false => {}
        }
        true
    }

    fn enable(&self) {
        self.input.enable();
        self.send_cursor();
        self.input.commit();
    }

    fn send_cursor(&self) {
        if let Some(LogicalRect { position, size }) = self.cursor {
            self.input.set_cursor_rectangle(
                position.left,
                position.top,
                size.width.into(),
                size.height.into(),
            );
        }
    }

    /// Have the input method start anew. What it was composing is the business of egui, which
    /// keeps the text.
    pub(super) fn interrupt(&mut self) {
        self.composition = Composition::default();
        if self.is_enabled {
            self.enable();
        }
    }

    /// Note that a key went to the window itself.
    pub(super) fn key_pressed(&mut self) {
        self.composition.forget_written();
    }

    fn entered(&mut self) {
        self.is_entered = true;
        self.engage();
    }

    /// Returns what the text field has to know.
    fn left(&mut self) -> Option<ImeEvent> {
        self.is_entered = false;
        self.engage();
        self.composition.forget()
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(text_input) = &mut state.seat.text_input else {
            return;
        };
        if text_input.input.id() != proxy.id() {
            return;
        }
        let composition = &mut text_input.composition;
        let events = match event {
            zwp_text_input_v3::Event::Enter { .. } => {
                text_input.entered();
                Vec::new()
            }
            zwp_text_input_v3::Event::Leave { .. } => text_input.left().into_iter().collect(),
            zwp_text_input_v3::Event::PreeditString {
                text,
                cursor_begin,
                cursor_end,
            } => {
                composition.compose(text.unwrap_or_default(), cursor_begin, cursor_end);
                Vec::new()
            }
            zwp_text_input_v3::Event::CommitString { text } => {
                composition.write(text.unwrap_or_default());
                Vec::new()
            }
            zwp_text_input_v3::Event::DeleteSurroundingText { before_length, .. } => {
                composition.delete(before_length);
                Vec::new()
            }
            zwp_text_input_v3::Event::Done { .. } => composition.finish(),
            _ => Vec::new(),
        };
        events
            .into_iter()
            .for_each(|event| state.push_input(InputEvent::Composed(event)));
    }
}

delegate_noop!(State: ZwpTextInputManagerV3);
