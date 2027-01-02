//! The input method, which composes text from several keys.
//!
//! An input method is another program, and nothing here waits for it. Until it has
//! answered, and if it never does, keys go to the window as they are.

use crate::{
    panics::caught,
    scale::Scale,
    units::pixel_position,
    x11::display::{Display, unless_lost},
};
use egui::{ImeEvent, Pos2};
use session::{Context, Session};
use std::mem::take;
use x11rb::{
    NONE,
    errors::ConnectionError,
    protocol::{
        Event,
        xproto::{ChangeWindowAttributesAux, ConnectionExt, EventMask, KeyPressEvent, Window},
    },
    rust_connection::RustConnection,
};
use xim::{
    AttributeName, Client, ClientCore, ClientError, ForwardEventFlag, Point, Request,
    x11rb::X11rbClient,
};

mod session;

/// What the input method gives to the window.
#[derive(Clone, Debug)]
pub(crate) enum ImeOutput {
    Composition(ImeEvent),
    /// A key that the input method has no use for.
    Key(KeyPressEvent),
}

type XimClient<'display> = X11rbClient<&'display RustConnection>;

struct Link<'display> {
    client: XimClient<'display>,
    session: Session,
    /// The window of the input method, which is gone when the input method is.
    server: Window,
}

pub(crate) struct Ime<'display> {
    display: &'display Display,
    window: Window,
    /// The name of the input method that the user chose.
    name: Option<String>,
    link: Option<Link<'display>>,
    /// Where the text cursor is, in pixels. `None` while nothing takes text.
    cursor: Option<(i16, i16)>,
    is_focused: bool,
    /// Whether the input method has been told that this window has the focus.
    is_engaged: bool,
}

impl<'display> Ime<'display> {
    pub(crate) fn new(
        display: &'display Display,
        window: Window,
        name: Option<String>,
    ) -> Result<Self, ConnectionError> {
        let mut ime = Self {
            display,
            window,
            name,
            link: None,
            cursor: None,
            is_focused: false,
            is_engaged: false,
        };
        ime.connect()?;
        Ok(ime)
    }

    /// Begin to talk to the input method, if it runs.
    fn connect(&mut self) -> Result<(), ConnectionError> {
        self.disconnect();
        let Some(name) = self.name.as_deref() else {
            return Ok(());
        };
        let Some(server) = self.find_server(name)? else {
            return Ok(());
        };
        let connection = &self.display.connection;
        let attributes = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
        connection.change_window_attributes(server, &attributes)?;
        let start = || XimClient::init(connection, self.display.screen, Some(name));
        self.link = caught(start).ok().and_then(Result::ok).map(|client| Link {
            client,
            session: Session::new(self.window),
            server,
        });
        Ok(())
    }

    fn disconnect(&mut self) {
        self.link = None;
        self.is_engaged = false;
    }

    fn find_server(&self, name: &str) -> Result<Option<Window>, ConnectionError> {
        let connection = &self.display.connection;
        let selection = format!("@server={name}");
        let atom = connection.intern_atom(true, selection.as_bytes())?.reply();
        let Some(atom) = unless_lost(atom)?.filter(|reply| reply.atom != NONE) else {
            return Ok(None);
        };
        let owner = connection.get_selection_owner(atom.atom)?.reply();
        Ok(unless_lost(owner)?
            .map(|reply| reply.owner)
            .filter(|owner| *owner != NONE))
    }

    /// Returns what the input method gave, in order.
    pub(crate) fn handle(&mut self, event: &Event) -> Result<Vec<ImeOutput>, ConnectionError> {
        let Some(link) = &mut self.link else {
            if self.is_start_of_server(event) {
                self.connect()?;
            }
            return Ok(Vec::new());
        };
        if matches!(event, Event::DestroyNotify(event) if event.window == link.server) {
            let output = link.session.abandon();
            self.disconnect();
            self.connect()?;
            return Ok(output);
        }
        // A message that makes no sense is skipped.
        self.guarded(|link| link.client.filter_event(event, &mut link.session));
        let output = match &mut self.link {
            Some(link) => take(&mut link.session.output),
            None => Vec::new(),
        };
        self.engage();
        Ok(output)
    }

    /// An input method announces itself on the root window.
    fn is_start_of_server(&self, event: &Event) -> bool {
        let Event::PropertyNotify(change) = event else {
            return false;
        };
        change.window == self.display.root && change.atom == self.display.atoms.XIM_SERVERS
    }

    /// Run a request, and do without the input method from now on if the client
    /// panics, as it does on a text that it cannot decode.
    fn guarded<Output>(
        &mut self,
        request: impl FnOnce(&mut Link<'display>) -> Result<Output, ClientError>,
    ) {
        if let Some(link) = &mut self.link
            && caught(|| request(link)).is_err()
        {
            self.disconnect();
        }
    }

    /// Hand a key to the input method. Returns whether it took it.
    pub(crate) fn takes_key(&mut self, event: &KeyPressEvent) -> bool {
        let Some(context) = self.context().filter(|_| self.is_engaged) else {
            return false;
        };
        let wants = self
            .link
            .as_ref()
            .is_some_and(|link| link.session.wants(event));
        if !wants {
            return false;
        }
        let Context { method, id } = context;
        self.guarded(|link| {
            link.client
                .forward_event(method, id, ForwardEventFlag::empty(), event)
        });
        self.link.is_some()
    }

    fn context(&self) -> Option<Context> {
        self.link.as_ref()?.session.context()
    }

    pub(crate) fn is_focused(&self) -> bool {
        self.is_focused
    }

    pub(crate) fn set_focused(&mut self, is_focused: bool) {
        self.is_focused = is_focused;
        self.engage();
    }

    /// Tell where the text cursor is, or that nothing takes text.
    pub(crate) fn set_cursor(&mut self, cursor: Option<Pos2>, scale: Scale) {
        let cursor = cursor.map(|position| pixel_position(position, scale));
        let has_moved = cursor != self.cursor;
        self.cursor = cursor;
        if has_moved && self.is_engaged {
            self.send_cursor();
        }
        self.engage();
    }

    /// Give up what is being composed, as when the user clicks elsewhere.
    pub(crate) fn interrupt(&mut self) {
        let Some(Context { method, id }) = self.context() else {
            return;
        };
        self.guarded(|link| {
            link.session.forget_preedit();
            link.client.send_req(Request::ResetIc {
                input_method_id: method,
                input_context_id: id,
            })
        });
    }

    /// Tell the input method whether a text field of this window has the focus.
    fn engage(&mut self) {
        let Some(Context { method, id }) = self.context() else {
            return;
        };
        let wants_text = self.is_focused && self.cursor.is_some();
        if wants_text == self.is_engaged {
            return;
        }
        self.is_engaged = wants_text;
        if wants_text {
            self.guarded(|link| link.client.set_focus(method, id));
            self.send_cursor();
        } else {
            self.guarded(|link| link.client.unset_focus(method, id));
        }
    }

    fn send_cursor(&mut self) {
        let (Some(Context { method, id }), Some((x, y))) = (self.context(), self.cursor) else {
            return;
        };
        self.guarded(|link| {
            let attributes = link
                .client
                .build_ic_attributes()
                .nested_list(AttributeName::PreeditAttributes, |attributes| {
                    attributes.push(AttributeName::SpotLocation, Point { x, y });
                })
                .build();
            link.client.set_ic_values(method, id, attributes)
        });
    }
}
