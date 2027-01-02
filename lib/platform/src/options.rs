use crate::{pointer_theme::PointerTheme, scale::Scale};
use egui::{ColorImage, Vec2, vec2};
use std::{
    env,
    path::{Path, PathBuf},
    time::Duration,
};

#[cfg(test)]
mod tests;

/// Who draws the frame and the title bar of a window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Decorations {
    /// The app draws its own header bar. See `Window::begin_move`.
    #[default]
    Client,
    /// The window manager draws them.
    Server,
}

/// How long other programs may take.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Patience {
    /// For each step of a copy or a paste, before the text is given up.
    pub clipboard: Duration,
    /// For each of the two steps in which a Wayland compositor answers a new window, before it
    /// is given up.
    pub compositor: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            clipboard: Duration::from_secs(10),
            compositor: Duration::from_secs(5),
        }
    }
}

/// How a window looks when it opens.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub title: String,
    /// The name that the desktop finds the launcher and its icon by.
    pub app_id: String,
    /// In points.
    pub size: Vec2,
    /// In points.
    pub min_size: Vec2,
    pub is_maximized: bool,
    pub decorations: Decorations,
    /// The same picture in any number of sizes.
    pub icons: Vec<ColorImage>,
    /// The scale that the user chose. It wins over the environment and the desktop.
    pub scale_override: Option<Scale>,
    pub patience: Patience,
    pub environment: Environment,
}

impl WindowOptions {
    /// Describe a window in the environment of the process.
    #[must_use]
    pub fn new(app_id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            app_id: app_id.into(),
            size: vec2(1024.0, 720.0),
            min_size: vec2(360.0, 240.0),
            is_maximized: false,
            decorations: Decorations::default(),
            icons: Vec::new(),
            scale_override: None,
            patience: Patience::default(),
            environment: Environment::of_process(),
        }
    }

    /// The scale that the user chose, if any. Otherwise the window follows the desktop.
    pub(crate) fn fixed_scale(&self) -> Option<Scale> {
        self.scale_override.or(self.environment.scale)
    }
}

/// What a window learns from environment variables, and which window system the user
/// prefers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Environment {
    /// `DISPLAY`: the X server to show the window on.
    pub display: Option<String>,
    /// `WAYLAND_DISPLAY`: the socket of the compositor to show the window on.
    pub wayland_socket: Option<PathBuf>,
    /// The input method that `XMODIFIERS` names, such as `ibus` or `fcitx`.
    pub input_method: Option<String>,
    /// `GITGRS_SCALE`: how many pixels a point takes.
    pub scale: Option<Scale>,
    /// `DBUS_SESSION_BUS_ADDRESS`: where the desktop portal is found.
    pub session_bus: Option<String>,
    /// `XDG_ACTIVATION_TOKEN`: lets the window come to the front, from the program that
    /// started this one.
    pub activation_token: Option<String>,
    pub pointer_theme: PointerTheme,
    /// Use Wayland where the desktop offers X11 as well.
    pub prefers_wayland: bool,
}

impl Environment {
    #[must_use]
    pub fn of_process() -> Self {
        Self::new(|name| env::var(name).ok().filter(|value| !value.is_empty()))
    }

    fn new(variable: impl Fn(&str) -> Option<String>) -> Self {
        let runtime_directory = variable("XDG_RUNTIME_DIR");
        Self {
            display: variable("DISPLAY"),
            wayland_socket: variable("WAYLAND_DISPLAY")
                .and_then(|name| wayland_socket(name, runtime_directory.as_deref())),
            input_method: variable("XMODIFIERS").and_then(|modifiers| input_method(&modifiers)),
            scale: variable("GITGRS_SCALE")
                .map(|scale| scale.parse())
                .and_then(Result::ok),
            session_bus: variable("DBUS_SESSION_BUS_ADDRESS")
                .or_else(|| Some(format!("unix:path={}/bus", runtime_directory?))),
            activation_token: variable("XDG_ACTIVATION_TOKEN"),
            pointer_theme: PointerTheme::new(&variable),
            prefers_wayland: false,
        }
    }
}

/// A name is that of a socket in the runtime directory, unless it is a whole path.
fn wayland_socket(name: String, runtime_directory: Option<&str>) -> Option<PathBuf> {
    let name = PathBuf::from(name);
    match name.is_absolute() {
        true => Some(name),
        false => Some(Path::new(runtime_directory?).join(name)),
    }
}

/// Find the name in a value such as `@im=ibus`.
fn input_method(modifiers: &str) -> Option<String> {
    modifiers
        .split('@')
        .find_map(|modifier| modifier.strip_prefix("im="))
        .filter(|name| !["", "none"].contains(name))
        .map(str::to_owned)
}
