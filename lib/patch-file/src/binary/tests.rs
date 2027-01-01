use super::{encode, write_line};
use pretty_assertions::assert_eq;

fn line(bytes: &[u8]) -> String {
    let mut output = Vec::new();
    write_line(&mut output, bytes).unwrap();
    String::from_utf8(output).unwrap()
}

#[test]
fn four_bytes_become_five_digits() {
    assert_eq!(&encode([0; 4]), b"00000");
    assert_eq!(&encode([0, 0, 0, 84]), b"0000~");
    assert_eq!(&encode([0, 0, 0, 85]), b"00010");
    assert_eq!(&encode([255; 4]), b"|NsC0");
}

#[test]
fn a_line_begins_with_its_length_and_is_padded() {
    assert_eq!(line(&[0]), "A00000\n");
    assert_eq!(line(&[0; 5]), "E0000000000\n");
    assert!(line(&[0; 26]).starts_with('Z'));
    assert!(line(&[0; 27]).starts_with('a'));
    assert!(line(&[0; 52]).starts_with('z'));
}
