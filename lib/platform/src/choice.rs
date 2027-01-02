//! Which window system a window uses.

use crate::options::Environment;
use std::path::Path;

#[cfg(test)]
mod tests;

/// A window system that the desktop offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Offer<'environment> {
    X11,
    /// With the socket of the compositor.
    Wayland(&'environment Path),
}

/// Whether Wayland comes first where the desktop offers X11 as well and the user has no
/// preference.
const IS_WAYLAND_DEFAULT: bool = false;

/// The window systems to try, in order. The second one is for when the first one cannot be
/// reached.
pub(crate) fn offers(environment: &Environment) -> Vec<Offer<'_>> {
    let socket = environment.wayland_socket.as_deref();
    let wayland = socket.map(Offer::Wayland);
    let x11 = environment.display.as_ref().map(|_| Offer::X11);
    let in_order = match environment.prefers_wayland || IS_WAYLAND_DEFAULT {
        true => [wayland, x11],
        false => [x11, wayland],
    };
    in_order.into_iter().flatten().collect()
}
