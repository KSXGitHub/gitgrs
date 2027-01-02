//! The window, its input and its fonts, without a shared library.

pub mod fonts;

pub use app::App;
pub use appearance::ThemePreference;
pub use error::PlatformError;
pub use event_loop::run;
pub use handle::WindowHandle;
pub use options::{Decorations, Environment, Patience, WindowOptions};
pub use pointer_theme::PointerTheme;
pub use portal::{Portal, PortalError};
pub use scale::{InvalidScale, Scale};
pub use window::{ResizeEdge, Window, WindowRequest, WindowState};

mod app;
mod appearance;
mod choice;
mod clipboard;
mod dbus;
mod error;
mod event_loop;
mod handle;
mod input;
mod keyboard;
mod options;
mod pacer;
mod panics;
mod pointer_theme;
mod portal;
mod scale;
mod shared_picture;
mod stale;
mod take;
mod units;
mod wayland;
mod window;
mod window_system;
mod x11;
