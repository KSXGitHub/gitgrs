use super::caught;
use pretty_assertions::assert_eq;
use std::panic::panic_any;

#[test]
fn a_panic_becomes_its_message() {
    let number = 5;
    assert_eq!(caught(|| number), Ok(5));
    assert_eq!(
        caught(|| panic!("broken")),
        Err::<(), _>("broken".to_owned()),
    );
    let formatted = caught(|| panic!("broken {number}"));
    assert_eq!(formatted, Err::<(), _>("broken 5".to_owned()));
    let wordless = caught(|| panic_any(number));
    assert_eq!(wordless, Err::<(), _>("unknown error".to_owned()));
}
