//! Keyboard layouts for tests, which do not depend on those of the machine.

use super::KeyState;
use kbvm::{
    GroupIndex, Keycode, ModifierMask,
    lookup::LookupTable,
    xkb::{Context, diagnostic::WriteToStderr},
};

/// An English and a Russian layout. In the first, the key of the digit 2 writes `é`, the key
/// that is labelled B elsewhere writes `x`, and the one of Backspace writes `ứ`.
pub(crate) const LAYOUTS: &str = r#"
xkb_keymap {
  xkb_keycodes { <AE02> = 11; <BKSP> = 22; <AD03> = 26; <RTRN> = 36; <AC01> = 38; <AB03> = 54; <AB04> = 55; <AB05> = 56; <KPAD> = 86; <DELE> = 119; };
  xkb_types {
    type "ONE_LEVEL" { modifiers = none; };
    type "ALPHABETIC" { modifiers = Shift+Lock; map[Shift] = 2; map[Lock] = 2; };
    type "THREE_LEVEL" { modifiers = Shift+Mod5; map[Shift] = 2; map[Mod5] = 3; };
    type "CTRL_ALT" { modifiers = Control+Mod1; map[Control+Mod1] = 2; map[Control] = 1; };
  };
  xkb_compat { };
  xkb_symbols {
    key <AE02> { [ eacute ] };
    key <BKSP> { [ U1EE9 ] };
    key <AD03> { type = "THREE_LEVEL", [ e, E, EuroSign ] };
    key <RTRN> { [ Return ] };
    key <AC01> {
      type = "ALPHABETIC",
      symbols[Group1] = [ a, A ],
      symbols[Group2] = [ Cyrillic_ef, Cyrillic_EF ]
    };
    key <AB04> { [ v, V ] };
    key <AB05> {
      type = "ALPHABETIC",
      symbols[Group1] = [ x, X ],
      symbols[Group2] = [ Cyrillic_i, Cyrillic_I ]
    };
    key <KPAD> { type = "CTRL_ALT", [ KP_Add, XF86Next_VMode ] };
    key <DELE> { [ Delete ] };
    key <AB03> {
      type = "ALPHABETIC",
      symbols[Group1] = [ c, C ],
      symbols[Group2] = [ Cyrillic_es, Cyrillic_ES ]
    };
  };
};
"#;

pub(crate) const KEY_2: u8 = 11;
pub(crate) const KEY_BACKSPACE: u8 = 22;
pub(crate) const KEY_E: u8 = 26;
pub(crate) const KEY_RETURN: u8 = 36;
pub(crate) const KEY_A: u8 = 38;
pub(crate) const KEY_C: u8 = 54;
pub(crate) const KEY_V: u8 = 55;
pub(crate) const KEY_X: u8 = 56;
/// The plus of the keypad.
pub(crate) const KEY_PLUS: u8 = 86;
pub(crate) const KEY_DELETE: u8 = 119;
/// The key right of Return, which the layouts leave out.
pub(crate) const KEY_UNBOUND: u8 = 40;

pub(crate) const ENGLISH: GroupIndex = GroupIndex(0);
pub(crate) const RUSSIAN: GroupIndex = GroupIndex(1);

/// A key in the English layout.
pub(crate) fn key(code: u8, modifiers: ModifierMask) -> KeyState {
    KeyState {
        keycode: Keycode::from_x11(code.into()),
        modifiers,
        group: ENGLISH,
    }
}

pub(crate) fn layouts() -> LookupTable {
    let layouts = Context::builder()
        .build()
        .keymap_from_bytes(WriteToStderr, None, LAYOUTS)
        .unwrap();
    layouts.to_builder().build_lookup_table()
}
