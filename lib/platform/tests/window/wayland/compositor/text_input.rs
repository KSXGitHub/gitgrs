//! The input method, whose part a test plays.

use super::State;
use wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, Resource, WEnum};

/// What the input method knows of a text field.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Field {
    pub(crate) is_enabled: bool,
    /// Left, top, width and height of the text cursor.
    pub(crate) cursor: Option<[i32; 4]>,
    /// What the text is, and what the input method may do with it.
    pub(crate) content: Option<(ContentPurpose, ContentHint)>,
}

#[derive(Default)]
pub(crate) struct InputMethod {
    input: Option<ZwpTextInputV3>,
    pending: Field,
    pub(crate) field: Field,
    /// How many changes were committed.
    pub(crate) commits: u32,
    /// How often the input method began anew.
    pub(crate) starts: u32,
}

impl InputMethod {
    /// Whether a window listens to it.
    pub(crate) fn is_heard(&self) -> bool {
        self.input.as_ref().is_some_and(Resource::is_alive)
    }
}

impl State {
    /// Let the input method look at the window, or away from it.
    pub(crate) fn attend(&mut self, is_attentive: bool) {
        let surface = self.window().surface.clone();
        let input = self.input_method.input.as_ref().unwrap();
        match is_attentive {
            true => input.enter(&surface),
            false => {
                input.leave(&surface);
                self.input_method.field = Field::default();
            }
        }
    }

    /// Say something to the window, and have it take effect.
    pub(crate) fn compose(&self, say: impl FnOnce(&ZwpTextInputV3)) {
        let input = self.input_method.input.as_ref().unwrap();
        say(input);
        input.done(self.input_method.commits);
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpTextInputManagerV3,
        request: zwp_text_input_manager_v3::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request {
            state.input_method.input = Some(init.init(id, ()));
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpTextInputV3,
        request: zwp_text_input_v3::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let method = &mut state.input_method;
        match request {
            zwp_text_input_v3::Request::Enable => {
                method.pending = Field {
                    is_enabled: true,
                    ..Field::default()
                };
            }
            zwp_text_input_v3::Request::Disable => method.pending = Field::default(),
            zwp_text_input_v3::Request::SetCursorRectangle {
                x,
                y,
                width,
                height,
            } => method.pending.cursor = Some([x, y, width, height]),
            zwp_text_input_v3::Request::SetContentType {
                hint: WEnum::Value(hint),
                purpose: WEnum::Value(purpose),
            } => method.pending.content = Some((purpose, hint)),
            zwp_text_input_v3::Request::Commit => {
                // Real ones do not notice when a field is enabled again.
                if method.pending.is_enabled && !method.field.is_enabled {
                    method.starts += 1;
                }
                method.field = method.pending;
                method.commits += 1;
            }
            _ => {}
        }
    }
}
