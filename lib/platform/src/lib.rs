//! The window, its input and its fonts, without a shared library.

pub mod fonts;

pub use app::App;
pub use appearance::ThemePreference;
pub use error::PlatformError;
pub use event_loop::run;
pub use handle::WindowHandle;
pub use options::{Decorations, Environment, WindowOptions};
pub use portal::{Portal, PortalError};
pub use scale::{InvalidScale, Scale};
pub use window::{ResizeEdge, Window, WindowRequest, WindowState};

mod app;
mod appearance;
mod clipboard;
mod cursor;
mod dbus;
mod desktop;
mod devices;
mod display;
mod error;
mod event_loop;
mod handle;
mod ime;
mod input;
mod keyboard;
mod options;
mod pacer;
mod panics;
mod portal;
mod preedit;
mod presenter;
mod scale;
mod scroll;
mod surface;
mod take;
mod units;
mod window;
mod xsettings;
