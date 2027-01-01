use super::Accelerator;
use pretty_assertions::assert_eq;

fn parse(text: &str) -> Option<(bool, bool, bool, String)> {
    let Accelerator {
        control,
        shift,
        alt,
        key,
    } = Accelerator::parse(text)?;
    Some((control, shift, alt, key))
}

#[test]
fn modifiers_come_before_the_key() {
    for (text, expected) in [
        ("<Ctrl><Shift>E", (true, true, false, "E")),
        ("<Primary><alt>Return", (true, false, true, "Return")),
        (" F5 ", (false, false, false, "F5")),
    ] {
        let (control, shift, alt, key) = expected;
        let expected = Some((control, shift, alt, key.to_owned()));
        assert_eq!(parse(text), expected, "{text}");
    }
    for text in ["", "<Ctrl>", "<Hyper>E"] {
        assert_eq!(parse(text), None, "{text}");
    }
}
