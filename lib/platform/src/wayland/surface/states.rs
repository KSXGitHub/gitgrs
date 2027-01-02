use wayland_protocols::xdg::shell::client::xdg_toplevel::{State, WmCapabilities};

#[cfg(test)]
mod tests;

/// What the compositor says that the window is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct States {
    pub(crate) is_maximized: bool,
    pub(crate) is_active: bool,
    /// Whether the user cannot see the window.
    pub(crate) is_suspended: bool,
    /// Whether the window fills a place that it did not choose.
    is_tiled: bool,
}

impl States {
    /// Read the array of a configure event. States from a later version are ignored.
    pub(super) fn parse(states: &[u8]) -> Self {
        let mut parsed = Self::default();
        for state in numbers(states).map(State::try_from).filter_map(Result::ok) {
            match state {
                State::Maximized => parsed.is_maximized = true,
                State::Activated => parsed.is_active = true,
                State::Suspended => parsed.is_suspended = true,
                State::Fullscreen
                | State::TiledLeft
                | State::TiledRight
                | State::TiledTop
                | State::TiledBottom => parsed.is_tiled = true,
                _ => {}
            }
        }
        parsed
    }

    /// Whether the size of the window is the one to return to.
    pub(super) fn is_floating(self) -> bool {
        !self.is_maximized && !self.is_tiled
    }
}

/// Read the array of a `wm_capabilities` event.
pub(super) fn has_window_menu(capabilities: &[u8]) -> bool {
    numbers(capabilities).any(|number| number == u32::from(WmCapabilities::WindowMenu))
}

/// An array of the protocol has the byte order of the machine. Bytes that are left over are
/// ignored.
fn numbers(array: &[u8]) -> impl Iterator<Item = u32> {
    let (numbers, _) = array.as_chunks();
    numbers.iter().copied().map(u32::from_ne_bytes)
}
