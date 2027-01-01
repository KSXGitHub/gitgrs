use super::{ByteOrder, padding, take_bytes, take_u8, take_u16, take_u32};
use pretty_assertions::assert_eq;

const INPUT: [u8; 5] = [1, 2, 3, 4, 5];

#[test]
fn a_number_is_read_in_the_order_asked_for() {
    assert_eq!(
        take_u16(&INPUT, ByteOrder::Little),
        Some((0x0201, &INPUT[2..])),
    );
    assert_eq!(
        take_u16(&INPUT, ByteOrder::Big),
        Some((0x0102, &INPUT[2..])),
    );
    assert_eq!(
        take_u32(&INPUT, ByteOrder::Little),
        Some((0x0403_0201, &INPUT[4..])),
    );
    assert_eq!(
        take_u32(&INPUT, ByteOrder::Big),
        Some((0x0102_0304, &INPUT[4..])),
    );
}

#[test]
fn an_input_that_is_too_short_is_declined() {
    assert_eq!(take_u8(&[]), None);
    assert_eq!(take_u16(&[1], ByteOrder::Little), None);
    assert_eq!(take_u32(&[1, 2, 3], ByteOrder::Big), None);
    assert_eq!(take_bytes(&INPUT, 6), None);
    assert_eq!(take_bytes(&INPUT, 5), Some((&INPUT[..], &[][..])));
}

#[test]
fn padding_reaches_the_next_multiple() {
    assert_eq!(
        [0, 1, 3, 4, 5].map(|length| padding(length, 4)),
        [0, 3, 1, 0, 3],
    );
    assert_eq!(padding(9, 8), 7);
}
