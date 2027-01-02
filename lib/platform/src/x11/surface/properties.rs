use crate::{
    error::PlatformError,
    options::{Decorations, WindowOptions},
    x11::display::Display,
};
use egui::ColorImage;
use gitgrs_raster::PixelSize;
use std::{fs, process};
use x11rb::{
    COPY_FROM_PARENT, NONE,
    connection::{Connection, RequestConnection},
    errors::{ConnectionError, ReplyOrIdError},
    properties::{WmHints, WmSizeHints},
    protocol::{
        sync::{self, ConnectionExt as _, Counter, Int64},
        xproto::{
            AtomEnum, Colormap, ColormapAlloc, ConnectionExt as _, CreateWindowAux, EventMask,
            Gravity, PropMode, Window, WindowClass,
        },
    },
    wrapper::ConnectionExt as _,
};

/// The most characters of a title that the window manager is told.
const LONGEST_TITLE: usize = 1024;

/// The widest picture that is offered as an icon, so that it fits into a request.
const WIDEST_ICON: usize = 256;

/// The flag of `_MOTIF_WM_HINTS` that gives its third number a meaning.
const MOTIF_DECORATIONS: u32 = 2;

pub(super) fn create(
    display: &Display,
    window: Window,
    size: PixelSize,
) -> Result<(), ReplyOrIdError> {
    let events = EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::ENTER_WINDOW
        | EventMask::EXPOSURE
        | EventMask::FOCUS_CHANGE
        | EventMask::KEY_PRESS
        | EventMask::KEY_RELEASE
        | EventMask::LEAVE_WINDOW
        | EventMask::POINTER_MOTION
        | EventMask::PROPERTY_CHANGE
        | EventMask::STRUCTURE_NOTIFY;
    // Without a background, the window keeps its pixels while it is resized.
    let attributes = CreateWindowAux::new()
        .background_pixmap(NONE)
        .border_pixel(0)
        .bit_gravity(Gravity::NORTH_WEST)
        .event_mask(events)
        .colormap(colormap(display)?);
    display.connection.create_window(
        display.visual.depth,
        window,
        display.root,
        0,
        0,
        size.width,
        size.height,
        0,
        WindowClass::INPUT_OUTPUT,
        display.visual.id,
        &attributes,
    )?;
    Ok(())
}

/// A window whose visual is not the one of the root needs a colormap of its own.
fn colormap(display: &Display) -> Result<Colormap, ReplyOrIdError> {
    if display.is_root_visual {
        return Ok(COPY_FROM_PARENT);
    }
    let colormap = display.connection.generate_id()?;
    let visual = display.visual.id;
    display
        .connection
        .create_colormap(ColormapAlloc::NONE, colormap, display.root, visual)?;
    Ok(colormap)
}

/// Create the counter that says which size is on the screen. `None` if the server
/// has no counters.
pub(super) fn resize_counter(display: &Display) -> Result<Option<Counter>, PlatformError> {
    let connection = &display.connection;
    let extension = connection.extension_information(sync::X11_EXTENSION_NAME)?;
    if extension.is_none() {
        return Ok(None);
    }
    connection.sync_initialize(3, 1)?;
    let counter = connection.generate_id()?;
    connection.sync_create_counter(counter, Int64::default())?;
    Ok(Some(counter))
}

/// Set the properties that stay as they are while the window exists.
pub(super) fn describe(
    display: &Display,
    window: Window,
    options: &WindowOptions,
    counter: Option<Counter>,
) -> Result<(), ConnectionError> {
    let atoms = &display.atoms;
    let connection = &display.connection;
    let set_numbers = |property, kind, numbers: &[u32]| {
        connection
            .change_property32(PropMode::REPLACE, window, property, kind, numbers)
            .map(drop)
    };
    let mut protocols = vec![atoms.WM_DELETE_WINDOW, atoms._NET_WM_PING];
    if let Some(counter) = counter {
        protocols.push(atoms._NET_WM_SYNC_REQUEST);
        let property = atoms._NET_WM_SYNC_REQUEST_COUNTER;
        set_numbers(property, AtomEnum::CARDINAL.into(), &[counter])?;
    }
    set_numbers(atoms.WM_PROTOCOLS, AtomEnum::ATOM.into(), &protocols)?;
    let kind = [atoms._NET_WM_WINDOW_TYPE_NORMAL];
    set_numbers(atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM.into(), &kind)?;
    if options.is_maximized {
        let states = [
            atoms._NET_WM_STATE_MAXIMIZED_HORZ,
            atoms._NET_WM_STATE_MAXIMIZED_VERT,
        ];
        set_numbers(atoms._NET_WM_STATE, AtomEnum::ATOM.into(), &states)?;
    }
    let is_decorated = options.decorations == Decorations::Server;
    let hints = [MOTIF_DECORATIONS, 0, u32::from(is_decorated), 0, 0];
    set_numbers(atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &hints)?;
    let icons: Vec<_> = options.icons.iter().flat_map(icon).collect();
    set_numbers(atoms._NET_WM_ICON, AtomEnum::CARDINAL.into(), &icons)?;
    let hints = WmHints {
        input: Some(true),
        ..WmHints::new()
    };
    hints.set(connection, window)?;
    describe_process(display, window)?;
    describe_class(display, window, &options.app_id)
}

/// The window manager offers to end a program that stops answering, if it knows which
/// program and on which machine.
fn describe_process(display: &Display, window: Window) -> Result<(), ConnectionError> {
    let connection = &display.connection;
    let Ok(machine) = fs::read_to_string("/proc/sys/kernel/hostname") else {
        return Ok(());
    };
    connection.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLIENT_MACHINE,
        AtomEnum::STRING,
        machine.trim().as_bytes(),
    )?;
    connection.change_property32(
        PropMode::REPLACE,
        window,
        display.atoms._NET_WM_PID,
        AtomEnum::CARDINAL,
        &[process::id()],
    )?;
    Ok(())
}

fn describe_class(display: &Display, window: Window, app_id: &str) -> Result<(), ConnectionError> {
    display.connection.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        format!("{app_id}\0{app_id}\0").as_bytes(),
    )?;
    Ok(())
}

/// The picture as `_NET_WM_ICON` has it: its width, its height, and its pixels as
/// ARGB with straight alpha.
fn icon(image: &ColorImage) -> Vec<u32> {
    let [width, height] = image.resolution();
    if width.max(height) > WIDEST_ICON {
        return Vec::new();
    }
    let size = [width, height].map(|side| u32::try_from(side).unwrap_or_default());
    let pixels = image.pixels().iter().map(|pixel| {
        let [red, green, blue, alpha] = pixel.to_srgba_unmultiplied();
        u32::from_be_bytes([alpha, red, green, blue])
    });
    size.into_iter().chain(pixels).collect()
}

pub(super) fn set_title(
    display: &Display,
    window: Window,
    title: &str,
) -> Result<(), ConnectionError> {
    let title: String = title.chars().take(LONGEST_TITLE).collect();
    let atoms = &display.atoms;
    for property in [atoms._NET_WM_NAME, AtomEnum::WM_NAME.into()] {
        let kind = atoms.UTF8_STRING;
        display.connection.change_property8(
            PropMode::REPLACE,
            window,
            property,
            kind,
            title.as_bytes(),
        )?;
    }
    Ok(())
}

pub(super) fn set_min_size(
    display: &Display,
    window: Window,
    size: PixelSize,
) -> Result<(), ConnectionError> {
    let hints = WmSizeHints {
        min_size: Some((size.width.into(), size.height.into())),
        ..WmSizeHints::new()
    };
    hints.set_normal_hints(&display.connection, window)?;
    Ok(())
}
