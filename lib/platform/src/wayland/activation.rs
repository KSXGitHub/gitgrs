//! Brings a window to the front.
//!
//! A compositor lets a window come to the front only with a token from the one that the user
//! is working with. So the window that is to be raised has the last one that had the focus
//! ask for it.

use super::{State, Status};
use crate::handle::WindowHandle;
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1::{self, XdgActivationTokenV1},
    xdg_activation_v1::XdgActivationV1,
};

/// A window of this program that had the focus last among those of a compositor.
struct Focused {
    socket: PathBuf,
    window: WindowHandle,
}

/// At most one for each compositor, whose tokens are of no use to another one.
static LAST_FOCUSED: Mutex<Vec<Focused>> = Mutex::new(Vec::new());

fn last_focused() -> MutexGuard<'static, Vec<Focused>> {
    LAST_FOCUSED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The window that a token is for.
pub(super) enum Beneficiary {
    ThisWindow,
    Other(WindowHandle),
}

impl State {
    /// Note that this window has the focus.
    pub(super) fn note_focus(&self) {
        let Status { socket, handle, .. } = &self.status;
        let mut focused = last_focused();
        focused.retain(|one| one.socket != *socket);
        focused.push(Focused {
            socket: socket.clone(),
            window: handle.clone(),
        });
    }

    /// Note that this window is gone.
    pub(super) fn forget_focus(&self) {
        last_focused().retain(|one| !one.window.is_same(&self.status.handle));
    }

    /// Bring this window to the front.
    pub(super) fn raise(&self) {
        let Status { socket, handle, .. } = &self.status;
        let helper = last_focused()
            .iter()
            .filter(|one| one.socket == *socket)
            .find(|one| !one.window.is_same(handle))
            .map(|one| one.window.clone());
        match helper {
            Some(window) => window.change_news(|news| news.token_requests.push(handle.clone())),
            None => self.ask_for_token(Beneficiary::ThisWindow),
        }
    }

    /// Ask for a token that lets a window come to the front.
    pub(super) fn ask_for_token(&self, beneficiary: Beneficiary) {
        let Some(activation) = &self.globals.desktop.activation else {
            return;
        };
        let token = activation.get_activation_token(&self.queue, beneficiary);
        if let Some((seat, serial)) = self.seat.cause() {
            token.set_serial(serial.0, seat);
        }
        token.set_surface(self.surface.wl_surface());
        token.commit();
    }

    /// Come to the front with a token.
    pub(super) fn activate(&self, token: String) {
        if let Some(activation) = &self.globals.desktop.activation {
            activation.activate(token, self.surface.wl_surface());
        }
    }
}

impl Dispatch<XdgActivationTokenV1, Beneficiary> for State {
    fn event(
        state: &mut Self,
        request: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        beneficiary: &Beneficiary,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            match beneficiary {
                Beneficiary::ThisWindow => state.activate(token),
                Beneficiary::Other(window) => {
                    window.change_news(|news| news.activation_token = Some(token));
                }
            }
            request.destroy();
        }
    }
}

delegate_noop!(State: ignore XdgActivationV1);
