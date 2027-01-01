use super::{Ink, Look, Styled};
use pretty_assertions::assert_eq;

fn plain(output: &str) -> String {
    Styled::parse(output).text
}

/// The parts of the first line with the looks that are not plain.
fn looks(output: &str) -> Vec<(String, Look)> {
    let styled = Styled::parse(output);
    let mut start = 0;
    let parts = styled.runs(0).iter().map(|run| {
        let end = start + run.length;
        let part = (
            styled.text.get(start..end).unwrap_or_default().to_owned(),
            run.look,
        );
        start = end;
        part
    });
    let parts = parts.filter(|(_, look)| *look != Look::default());
    parts.collect()
}

fn ink(output: &str) -> Ink {
    looks(output)[0].1.ink
}

#[test]
fn a_sequence_that_is_no_colour_takes_nothing_with_it() {
    assert_eq!(plain("a\u{1b}[Kmore"), "amore");
    assert_eq!(plain("a\u{1b}[2Jb\u{1b}(Bc\u{1b}=d"), "abcd");
    assert_eq!(plain("\u{1b}]0;title\u{7}a\u{1b}]8;;x\u{1b}\\b"), "ab");
    assert_eq!(plain("a\u{1b}[31"), "a");
    assert_eq!(plain("a\u{1b}"), "a");
    assert_eq!(plain("a\u{8}\tb\u{0}"), "a\tb");
}

#[test]
fn a_line_that_is_written_again_is_shown_once() {
    assert_eq!(
        plain("10%\r\u{1b}[32m100%\u{1b}[m\ndone\r\n"),
        "100%\ndone\n",
    );
    assert_eq!(plain("one\r"), "one");
}

#[test]
fn looks_last_until_they_are_changed() {
    let red = Look {
        ink: Ink::Named(1),
        ..Look::default()
    };
    let bold = Look {
        is_bold: true,
        ..red
    };
    let underlined = Look {
        is_underlined: true,
        ..Look::default()
    };
    assert_eq!(
        looks("a\u{1b}[31mé\u{1b}[1mc\u{1b}[22md\u{1b}[0me\u{1b}[4mf\u{1b}[24mg"),
        [
            ("é".to_owned(), red),
            ("c".to_owned(), bold),
            ("d".to_owned(), red),
            ("f".to_owned(), underlined),
        ],
    );
}

#[test]
fn every_kind_of_colour_is_known() {
    for (numbers, expected) in [
        ("37", Ink::Named(7)),
        ("90", Ink::Named(8)),
        ("97", Ink::Named(15)),
        ("38;5;9", Ink::Named(9)),
        ("38;5;196", Ink::Exact([255, 0, 0])),
        ("38;5;110", Ink::Exact([135, 175, 215])),
        ("38;5;232", Ink::Exact([8; 3])),
        ("38;5;255", Ink::Exact([238; 3])),
        ("38;2;1;2;3", Ink::Exact([1, 2, 3])),
        // The blink in the numbers of a background is none.
        ("48;5;31;32", Ink::Named(2)),
    ] {
        assert_eq!(ink(&format!("\u{1b}[{numbers}ma")), expected, "{numbers}");
    }
    assert!(!Styled::parse("\u{1b}[31m\u{1b}[39ma").has_looks());
    assert!(!Styled::parse("\u{1b}[48;5;1ma").has_looks());
}
