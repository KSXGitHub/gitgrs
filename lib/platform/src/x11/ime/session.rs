use super::ImeOutput;
use crate::x11::preedit::{Preedit, PreeditChange};
use egui::ImeEvent;
use x11rb::protocol::xproto::{EventMask, KEY_PRESS_EVENT, KeyPressEvent, Window};
use xim::{
    AHashMap, AttributeName, CaretDirection, CaretStyle, Client, ClientError, ClientHandler,
    Feedback, ForwardEventFlag, InputStyle, InputStyleList, PreeditDrawStatus,
};

/// The language to ask for. It decides the encoding, and the answers are UTF-8.
const LOCALE: &str = "en_US.UTF-8";

/// The conversation that the input method has with one window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Context {
    pub(super) method: u16,
    pub(super) id: u16,
}

pub(super) struct Session {
    window: Window,
    context: Option<Context>,
    /// The events that the input method asked for.
    wanted: EventMask,
    preedit: Preedit,
    pub(super) output: Vec<ImeOutput>,
}

impl Session {
    pub(super) fn new(window: Window) -> Self {
        Self {
            window,
            context: None,
            wanted: EventMask::KEY_PRESS,
            preedit: Preedit::default(),
            output: Vec::new(),
        }
    }

    pub(super) fn context(&self) -> Option<Context> {
        self.context
    }

    pub(super) fn wants(&self, event: &KeyPressEvent) -> bool {
        self.wanted.contains(match is_press(event) {
            true => EventMask::KEY_PRESS,
            false => EventMask::KEY_RELEASE,
        })
    }

    /// Take the text that is being composed out of the text field.
    pub(super) fn forget_preedit(&mut self) {
        if self.preedit != Preedit::default() {
            self.preedit = Preedit::default();
            self.show_preedit();
        }
    }

    /// End the conversation, whose other side is gone.
    pub(super) fn abandon(&mut self) -> Vec<ImeOutput> {
        self.context = None;
        self.forget_preedit();
        std::mem::take(&mut self.output)
    }

    fn show_preedit(&mut self) {
        let text = self.preedit.text();
        let caret = (!text.is_empty()).then(|| self.preedit.caret());
        self.output.push(ImeOutput::Composition(ImeEvent::Preedit {
            text,
            active_range_chars: caret,
        }));
    }
}

fn is_press(event: &KeyPressEvent) -> bool {
    event.response_type == KEY_PRESS_EVENT
}

/// The styles that this window can have, the best one first: it draws the text that is
/// being composed itself, or it leaves that to the input method.
const STYLES: [InputStyle; 2] = [
    InputStyle::PREEDIT_CALLBACKS.union(InputStyle::STATUS_NOTHING),
    InputStyle::PREEDIT_NOTHING.union(InputStyle::STATUS_NOTHING),
];

fn best_style(offered: &[InputStyle]) -> InputStyle {
    let [_, simplest] = STYLES;
    STYLES
        .into_iter()
        .find(|style| offered.contains(style))
        .unwrap_or(simplest)
}

impl<XimClient: Client<XEvent = KeyPressEvent>> ClientHandler<XimClient> for Session {
    fn handle_connect(&mut self, client: &mut XimClient) -> Result<(), ClientError> {
        client.open(LOCALE)
    }

    fn handle_open(&mut self, client: &mut XimClient, method: u16) -> Result<(), ClientError> {
        client.get_im_values(method, &[AttributeName::QueryInputStyle])
    }

    fn handle_get_im_values(
        &mut self,
        client: &mut XimClient,
        method: u16,
        mut attributes: AHashMap<AttributeName, Vec<u8>>,
    ) -> Result<(), ClientError> {
        let offered = attributes
            .remove(&AttributeName::QueryInputStyle)
            .and_then(|bytes| xim::read::<InputStyleList>(&bytes).ok())
            .map_or_default(|list| list.styles);
        let attributes = client
            .build_ic_attributes()
            .push(AttributeName::InputStyle, best_style(&offered))
            .push(AttributeName::ClientWindow, self.window)
            .push(AttributeName::FocusWindow, self.window)
            .build();
        client.create_ic(method, attributes)
    }

    fn handle_create_ic(
        &mut self,
        _: &mut XimClient,
        method: u16,
        id: u16,
    ) -> Result<(), ClientError> {
        self.context = Some(Context { method, id });
        Ok(())
    }

    fn handle_set_event_mask(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
        forward_event_mask: u32,
        _: u32,
    ) -> Result<(), ClientError> {
        self.wanted = forward_event_mask.into();
        Ok(())
    }

    fn handle_commit(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
        text: &str,
    ) -> Result<(), ClientError> {
        self.preedit = Preedit::default();
        let commit = ImeEvent::Commit(text.to_owned());
        self.output.push(ImeOutput::Composition(commit));
        Ok(())
    }

    fn handle_forward_event(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
        _: ForwardEventFlag,
        event: KeyPressEvent,
    ) -> Result<(), ClientError> {
        self.output.push(ImeOutput::Key(event));
        Ok(())
    }

    fn handle_preedit_draw(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
        caret: i32,
        first: i32,
        length: i32,
        status: PreeditDrawStatus,
        text: &str,
        _: Vec<Feedback>,
    ) -> Result<(), ClientError> {
        let text = match status.contains(PreeditDrawStatus::NO_STRING) {
            true => "",
            false => text,
        };
        self.preedit.apply(PreeditChange {
            first,
            length,
            text,
            caret,
        });
        self.show_preedit();
        Ok(())
    }

    fn handle_preedit_caret(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
        position: &mut i32,
        direction: CaretDirection,
        _: CaretStyle,
    ) -> Result<(), ClientError> {
        if direction == CaretDirection::AbsolutePosition {
            self.preedit.move_caret(*position);
            self.show_preedit();
        }
        Ok(())
    }

    fn handle_preedit_done(
        &mut self,
        _: &mut XimClient,
        _: u16,
        _: u16,
    ) -> Result<(), ClientError> {
        self.forget_preedit();
        Ok(())
    }

    fn handle_disconnect(&mut self) {
        self.context = None;
    }
}
