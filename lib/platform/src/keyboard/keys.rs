use egui::Key;
use kbvm::{Keycode, Keysym, syms};

#[cfg(test)]
mod tests;

pub(super) fn logical_key(keysym: Keysym) -> Option<Key> {
    editing_key(keysym)
        .or_else(|| modifier_key(keysym))
        .or_else(|| multimedia_key(keysym))
        .or_else(|| function_key(keysym))
        .or_else(|| character_key(keysym))
}

fn editing_key(keysym: Keysym) -> Option<Key> {
    Some(match keysym {
        syms::Return | syms::KP_Enter | syms::ISO_Enter => Key::Enter,
        syms::Tab | syms::ISO_Left_Tab | syms::KP_Tab => Key::Tab,
        syms::Left | syms::KP_Left => Key::ArrowLeft,
        syms::Right | syms::KP_Right => Key::ArrowRight,
        syms::Up | syms::KP_Up => Key::ArrowUp,
        syms::Down | syms::KP_Down => Key::ArrowDown,
        syms::Home | syms::KP_Home => Key::Home,
        syms::End | syms::KP_End => Key::End,
        syms::Page_Up | syms::KP_Page_Up => Key::PageUp,
        syms::Page_Down | syms::KP_Page_Down => Key::PageDown,
        syms::Insert | syms::KP_Insert => Key::Insert,
        syms::Delete | syms::KP_Delete => Key::Delete,
        syms::BackSpace => Key::Backspace,
        syms::Escape => Key::Escape,
        syms::Clear | syms::KP_Begin => Key::Clear,
        syms::Menu => Key::Menu,
        syms::Help => Key::Help,
        syms::Pause | syms::Break => Key::Pause,
        syms::Print | syms::Sys_Req => Key::PrintScreen,
        _ => return None,
    })
}

fn modifier_key(keysym: Keysym) -> Option<Key> {
    Some(match keysym {
        syms::Shift_L => Key::ShiftLeft,
        syms::Shift_R => Key::ShiftRight,
        syms::Control_L => Key::ControlLeft,
        syms::Control_R => Key::ControlRight,
        syms::Alt_L | syms::Meta_L => Key::AltLeft,
        syms::Alt_R | syms::Meta_R | syms::ISO_Level3_Shift => Key::AltRight,
        syms::Super_L => Key::SuperLeft,
        syms::Super_R => Key::SuperRight,
        syms::Caps_Lock => Key::CapsLock,
        syms::Num_Lock => Key::NumLock,
        syms::Scroll_Lock => Key::ScrollLock,
        _ => return None,
    })
}

fn multimedia_key(keysym: Keysym) -> Option<Key> {
    Some(match keysym {
        syms::XF86Copy => Key::Copy,
        syms::XF86Cut => Key::Cut,
        syms::XF86Paste => Key::Paste,
        syms::XF86Back => Key::BrowserBack,
        syms::XF86Forward => Key::BrowserForward,
        syms::XF86Refresh | syms::XF86Reload => Key::BrowserRefresh,
        syms::XF86Search => Key::BrowserSearch,
        syms::XF86HomePage => Key::BrowserHome,
        syms::XF86Favorites => Key::BrowserFavorites,
        syms::XF86Stop => Key::BrowserStop,
        _ => return None,
    })
}

fn function_key(keysym: Keysym) -> Option<Key> {
    (syms::F1.0..=syms::F35.0)
        .contains(&keysym.0)
        .then(|| keysym.name().and_then(Key::from_name))
        .flatten()
}

fn character_key(keysym: Keysym) -> Option<Key> {
    let character = keysym.char()?;
    Key::from_name(character.encode_utf8(&mut [0; 4]))
}

/// The keys from `1` to `/` of a keyboard, in the order of their evdev codes.
const TYPING_BLOCK: [Key; 52] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
    Key::Minus,
    Key::Equals,
    Key::Backspace,
    Key::Tab,
    Key::Q,
    Key::W,
    Key::E,
    Key::R,
    Key::T,
    Key::Y,
    Key::U,
    Key::I,
    Key::O,
    Key::P,
    Key::OpenBracket,
    Key::CloseBracket,
    Key::Enter,
    Key::ControlLeft,
    Key::A,
    Key::S,
    Key::D,
    Key::F,
    Key::G,
    Key::H,
    Key::J,
    Key::K,
    Key::L,
    Key::Semicolon,
    Key::Quote,
    Key::Backtick,
    Key::ShiftLeft,
    Key::Backslash,
    Key::Z,
    Key::X,
    Key::C,
    Key::V,
    Key::B,
    Key::N,
    Key::M,
    Key::Comma,
    Key::Period,
    Key::Slash,
];

/// Whether the key writes a character. An on-screen keyboard puts its letters in any place,
/// so that one of them can be where others have Backspace.
pub(super) fn writes_character(key: Key) -> bool {
    let others = [
        Key::Backspace,
        Key::Tab,
        Key::Enter,
        Key::ControlLeft,
        Key::ShiftLeft,
    ];
    !others.contains(&key)
}

/// The key that an American keyboard has in this place. `None` outside the block
/// of letters, digits and punctuation.
pub(super) fn physical_key(keycode: Keycode) -> Option<Key> {
    const CODE_OF_FIRST: u32 = 2;
    let index = keycode.to_evdev().checked_sub(CODE_OF_FIRST)?;
    TYPING_BLOCK.get(usize::try_from(index).ok()?).copied()
}
