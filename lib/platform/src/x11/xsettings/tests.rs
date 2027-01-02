use super::XSettings;
use pretty_assertions::assert_eq;

/// Write the property the way a settings manager does, in either byte order.
struct Writer {
    is_big_endian: bool,
    bytes: Vec<u8>,
}

impl Writer {
    fn new(is_big_endian: bool, count: u32) -> Self {
        let mut writer = Self {
            is_big_endian,
            bytes: vec![u8::from(is_big_endian), 0, 0, 0],
        };
        writer.u32(7);
        writer.u32(count);
        writer
    }

    fn u16(&mut self, number: u16) {
        self.bytes.extend(match self.is_big_endian {
            true => number.to_be_bytes(),
            false => number.to_le_bytes(),
        });
    }

    fn u32(&mut self, number: u32) {
        self.bytes.extend(match self.is_big_endian {
            true => number.to_be_bytes(),
            false => number.to_le_bytes(),
        });
    }

    fn text(&mut self, text: &str) {
        self.bytes.extend(text.bytes());
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
    }

    fn header(&mut self, kind: u8, name: &str) {
        self.bytes.extend([kind, 0]);
        self.u16(name.len().try_into().unwrap());
        self.text(name);
        self.u32(3);
    }

    fn integer(mut self, name: &str, number: i32) -> Self {
        self.header(0, name);
        self.u32(number.cast_unsigned());
        self
    }

    fn string(mut self, name: &str, text: &str) -> Self {
        self.header(1, name);
        self.u32(text.len().try_into().unwrap());
        self.text(text);
        self
    }

    fn color(mut self, name: &str) -> Self {
        self.header(2, name);
        self.bytes.extend([9; 8]);
        self
    }
}

fn desktop(is_big_endian: bool) -> Vec<u8> {
    Writer::new(is_big_endian, 4)
        .integer("Xft/DPI", 98_304)
        .color("Net/Accent")
        .string("Net/ThemeName", "Adwaita-dark")
        .integer("Gdk/Negative", -2)
        .bytes
}

#[test]
fn settings_are_read_in_either_byte_order() {
    for is_big_endian in [false, true] {
        let settings = XSettings::parse(&desktop(is_big_endian)).unwrap();
        assert_eq!(settings.integer("Xft/DPI"), Some(98_304));
        assert_eq!(settings.integer("Gdk/Negative"), Some(-2));
        assert_eq!(settings.text("Net/ThemeName"), Some("Adwaita-dark"));
    }
}

#[test]
fn a_setting_of_another_type_or_name_is_absent() {
    let settings = XSettings::parse(&desktop(false)).unwrap();
    assert_eq!(settings.text("Xft/DPI"), None);
    assert_eq!(settings.integer("Net/ThemeName"), None);
    assert_eq!(settings.integer("Net/Accent"), None);
    assert_eq!(settings.text("Net/IconThemeName"), None);
}

#[test]
fn a_truncated_property_is_declined() {
    let whole = desktop(false);
    for length in 0..whole.len() {
        assert_eq!(XSettings::parse(&whole[..length]), None, "{length} bytes");
    }
}

#[test]
fn an_unknown_type_or_byte_order_is_declined() {
    let mut unknown_type = Writer::new(false, 1);
    unknown_type.header(3, "Net/Name");
    unknown_type.u32(0);
    assert_eq!(XSettings::parse(&unknown_type.bytes), None);
    assert_eq!(
        XSettings::parse(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        None,
    );
}
