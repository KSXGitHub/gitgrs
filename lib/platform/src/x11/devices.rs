//! The keyboard and the pointer as the server describes them.

use crate::{
    keyboard::KeyState,
    panics::caught,
    x11::{
        display::{Display, unless_lost},
        scroll::{Direction, ScrollAxis, SmoothScroll},
    },
};
use kbvm::{
    GroupIndex, Keycode, ModifierMask, builder::Builder, lookup::LookupTable, xkb::x11::KbvmX11Ext,
};
use x11rb::{
    connection::RequestConnection,
    errors::ConnectionError,
    protocol::{
        xinput::{
            self, ConnectionExt as _, Device, DeviceClass, DeviceClassData, EventMask, Fp3232,
            MotionEvent, ScrollType, XIEventMask,
        },
        xkb::{
            self, BoolCtrl, ConnectionExt as _, EventType, MapPart, PerClientFlag, SelectEventsAux,
            SelectEventsAuxNewKeyboardNotify, SelectEventsAuxStateNotify, StatePart,
        },
        xproto::{KeyButMask, Window},
    },
};

/// Ask to be told when the layouts or the modifiers change, and for a key that is held
/// down not to go up until the user lets it go.
pub(crate) fn watch_keyboard(display: &Display) -> Result<(), ConnectionError> {
    let connection = &display.connection;
    if connection.setup_xkb_extension().is_err() {
        return Ok(());
    }
    let device = xkb::ID::USE_CORE_KBD.into();
    let details = SelectEventsAux::new()
        .new_keyboard_notify(SelectEventsAuxNewKeyboardNotify {
            affect_new_keyboard: xkb::NKNDetail::KEYCODES,
            new_keyboard_details: xkb::NKNDetail::KEYCODES,
        })
        .state_notify(SelectEventsAuxStateNotify {
            affect_state: StatePart::MODIFIER_STATE,
            state_details: StatePart::MODIFIER_STATE,
        });
    let layouts = MapPart::KEY_TYPES | MapPart::KEY_SYMS | MapPart::MODIFIER_MAP;
    connection.xkb_select_events(
        device,
        EventType::from(0_u8),
        EventType::MAP_NOTIFY,
        layouts,
        layouts,
        &details,
    )?;
    let flag = PerClientFlag::DETECTABLE_AUTO_REPEAT;
    let none = BoolCtrl::default();
    connection
        .xkb_per_client_flags(device, flag, flag, none, none, none)?
        .discard_reply_and_errors();
    Ok(())
}

/// Read the layouts. An empty table, whose keys keep their places alone, if the server
/// has none to give.
pub(crate) fn keyboard_layouts(display: &Display) -> LookupTable {
    let connection = &display.connection;
    caught(|| {
        let keyboard = connection.get_xkb_core_device_id()?;
        connection.get_xkb_keymap(keyboard)
    })
    .ok()
    .and_then(Result::ok)
    .map_or_else(Builder::default, |keymap| keymap.to_builder())
    .build_lookup_table()
}

/// Read a core event, whose state holds the modifiers in its low byte and, since the XKB
/// extension is in use, the layout in bits 13 and 14.
pub(super) fn key_state(detail: u8, state: KeyButMask) -> KeyState {
    let state = u32::from(u16::from(state));
    KeyState {
        keycode: Keycode::from_x11(detail.into()),
        modifiers: ModifierMask(state & 0xff),
        group: GroupIndex((state >> 13) & 3),
    }
}

/// Ask for the motions of the pointer with their scrolling. Without the extension,
/// the wheel arrives as buttons.
pub(crate) fn watch_scrolling(display: &Display, window: Window) -> Result<(), ConnectionError> {
    let connection = &display.connection;
    let extension = connection.extension_information(xinput::X11_EXTENSION_NAME)?;
    if extension.is_none() {
        return Ok(());
    }
    let version = connection.xinput_xi_query_version(2, 2)?.reply();
    if unless_lost(version)?.is_none_or(|version| version.major_version < 2) {
        return Ok(());
    }
    let mask = EventMask {
        deviceid: Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::MOTION | XIEventMask::DEVICE_CHANGED],
    };
    connection.xinput_xi_select_events(window, &[mask])?;
    Ok(())
}

/// Read what the pointers can scroll and where they stand.
pub(crate) fn pointer_scrolling(display: &Display) -> Result<SmoothScroll, ConnectionError> {
    let connection = &display.connection;
    let extension = connection.extension_information(xinput::X11_EXTENSION_NAME)?;
    if extension.is_none() {
        return Ok(SmoothScroll::default());
    }
    let reply = connection
        .xinput_xi_query_device(Device::ALL_MASTER)?
        .reply();
    let axes = unless_lost(reply)?
        .iter()
        .flat_map(|reply| &reply.infos)
        .flat_map(|device| scroll_axes(&device.classes))
        .collect();
    Ok(SmoothScroll::new(axes))
}

pub(crate) fn scroll_axes(classes: &[DeviceClass]) -> Vec<ScrollAxis> {
    let value_of = |wanted: u16| {
        classes.iter().find_map(|class| match &class.data {
            DeviceClassData::Valuator(valuator) if valuator.number == wanted => {
                Some(number(valuator.value))
            }
            _ => None,
        })
    };
    classes
        .iter()
        .filter_map(|class| match &class.data {
            DeviceClassData::Scroll(scroll) => Some(ScrollAxis {
                number: scroll.number,
                direction: match scroll.scroll_type {
                    ScrollType::HORIZONTAL => Direction::Horizontal,
                    _ => Direction::Vertical,
                },
                increment: number(scroll.increment),
                value: value_of(scroll.number),
            }),
            _ => None,
        })
        .collect()
}

/// The valuators that a motion reports, by number and value.
pub(crate) fn valuators(motion: &MotionEvent) -> impl Iterator<Item = (u16, f64)> {
    let numbers = (0_u16..)
        .zip(&motion.valuator_mask)
        .flat_map(|(word, mask)| {
            (0_u16..32)
                .filter(move |bit| mask & (1 << bit) != 0)
                .map(move |bit| word.saturating_mul(32).saturating_add(bit))
        });
    numbers.zip(motion.axisvalues.iter().copied().map(number))
}

fn number(value: Fp3232) -> f64 {
    f64::from(value.integral) + f64::from(value.frac) / (f64::from(u32::MAX) + 1.0)
}

#[cfg(test)]
mod tests;
