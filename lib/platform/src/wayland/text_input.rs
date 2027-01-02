//! The input method, which composes text from several keys.

use super::{State, scale::LogicalRect};
use crate::window_system::InputEvent;
use composition::Composition;
use egui::ImeEvent;
use std::mem::replace;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3::ZwpTextInputManagerV3,
    zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
};

mod composition;

/// A text field, in the unit of length of the compositor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LogicalField {
    pub(super) cursor: LogicalRect,
    pub(super) is_secret: bool,
}

/// What the compositor calls the text input of a seat.
pub(super) struct TextInput {
    input: ZwpTextInputV3,
    /// Whether this window has the focus of the input method.
    is_entered: bool,
    /// `None` while nothing takes text.
    field: Option<LogicalField>,
    /// Whether the input method has been told that something takes text.
    is_enabled: bool,
    composition: Composition,
}

impl TextInput {
    pub(super) fn new(input: ZwpTextInputV3) -> Self {
        Self {
            input,
            is_entered: false,
            field: None,
            is_enabled: false,
            composition: Composition::default(),
        }
    }

    pub(super) fn destroy(&self) {
        self.input.destroy();
    }

    /// Tell what takes text, or that nothing does.
    pub(super) fn set_field(&mut self, field: Option<LogicalField>) {
        let before = replace(&mut self.field, field);
        if self.engage() || !self.is_enabled || before == field {
            return;
        }
        let [was_secret, is_secret] =
            [before, field].map(|field| field.is_some_and(|field| field.is_secret));
        if was_secret != is_secret {
            return self.start_anew();
        }
        self.send_cursor();
        self.input.commit();
    }

    /// Tell the input method whether a text field of this window has the focus. Returns
    /// whether that was news.
    fn engage(&mut self) -> bool {
        let wants_text = self.is_entered && self.field.is_some();
        if wants_text == self.is_enabled {
            return false;
        }
        self.is_enabled = wants_text;
        self.composition.forget_written();
        match wants_text {
            true => self.enable(),
            false if self.is_entered => self.disable(),
            // The protocol takes a window that was left for one without a text field.
            false => {}
        }
        true
    }

    /// Some compositors do not tell the input method when a text field that is enabled already
    /// is enabled again.
    fn start_anew(&self) {
        self.disable();
        self.enable();
    }

    fn disable(&self) {
        self.input.disable();
        self.input.commit();
    }

    fn enable(&self) {
        self.input.enable();
        let (hint, purpose) = match self.field.is_some_and(|field| field.is_secret) {
            true => (
                ContentHint::HiddenText | ContentHint::SensitiveData,
                ContentPurpose::Password,
            ),
            false => (ContentHint::None, ContentPurpose::Normal),
        };
        self.input.set_content_type(hint, purpose);
        self.send_cursor();
        self.input.commit();
    }

    fn send_cursor(&self) {
        if let Some(field) = self.field {
            let LogicalRect { position, size } = field.cursor;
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
            self.start_anew();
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
