use super::{BATCH_TIME, LONGEST_LINE, Line, Source, highlight};
use crate::Scheme;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{cell::Cell, path::Path, thread::sleep};

fn highlighted(path: &str, text: &str) -> Vec<Line> {
    let source = Source {
        path: Path::new(path),
        first_line: text.lines().next().unwrap_or_default(),
    };
    let scheme = Scheme::named("GitHub").expect("it exists");
    let mut lines = Vec::new();
    highlight(source, text.lines(), scheme, &Cancel::default(), |batch| {
        lines.extend(batch)
    });
    lines
}

/// The parts of a line that differ from plain text.
fn coloured<'text>(text: &'text str, line: &Line) -> Vec<&'text str> {
    let plain = Scheme::named("GitHub").expect("it exists").foreground();
    let mut start = 0;
    let parts = line.iter().map(|span| {
        let part = text
            .get(start..start + span.length as usize)
            .expect("whole characters");
        start += span.length as usize;
        (span.colour, part)
    });
    let parts = parts.filter(|(colour, _)| *colour != plain);
    parts.map(|(_, part)| part.trim()).collect()
}

#[test]
fn words_of_a_language_are_coloured() {
    let text = r#"let ế = "xin chào"; // ok"#;
    let lines = highlighted("src/a.rs", text);
    assert_eq!(lines.len(), 1);
    let coloured = coloured(text, &lines[0]);
    assert!(
        coloured.contains(&"let") && coloured.contains(&"// ok"),
        "{coloured:?}",
    );
    assert!(
        coloured.iter().any(|part| part.contains("xin chào")),
        "{coloured:?}",
    );
}

#[test]
fn a_comment_goes_on_over_lines() {
    let text = "/* one\n\ntwo */ three";
    let lines = highlighted("a.c", text);
    let coloured: Vec<_> = text
        .lines()
        .zip(&lines)
        .map(|(text, line)| coloured(text, line))
        .collect();
    assert_eq!(coloured, [vec!["/* one"], vec![], vec!["two */"]]);
}

#[test]
fn a_syntax_is_known_by_name_or_first_line() {
    assert!(!highlighted("Makefile", "all: a").is_empty());
    assert!(!highlighted("script", "#!/bin/sh\necho a").is_empty());
    assert!(!highlighted("dir/Cargo.lock", "[a]").is_empty());
    assert_eq!(highlighted("notes.unknown", "let a = 1;"), [] as [Line; 0]);
    assert_eq!(highlighted("notes.txt", "let a = 1;"), [] as [Line; 0]);
}

#[test]
fn a_long_line_is_coloured_up_to_a_point() {
    let text = format!("{}ế\nlet a;", "a".repeat(LONGEST_LINE - 1));
    let lines = highlighted("a.rs", &text);
    let length: u32 = lines[0].iter().map(|span| span.length).sum();
    assert_eq!(length as usize, LONGEST_LINE - 1);
    assert_eq!(coloured("let a;", &lines[1]), ["let"]);
}

#[test]
fn a_cancelled_job_sends_nothing_more() {
    let source = Source {
        path: Path::new("a.rs"),
        first_line: "",
    };
    let cancel = Cancel::default();
    let lines = (0..10).map(|index| {
        if index == 5 {
            cancel.cancel();
        }
        "let a;"
    });
    let scheme = Scheme::named("GitHub").expect("it exists");
    // A slow machine sends a batch before the job is cancelled.
    highlight(source, lines, scheme, &cancel, |batch| {
        assert!(!cancel.is_cancelled(), "{batch:?}");
    });
}

/// Otherwise nothing of a long file would have its colours before all of it has.
#[test]
fn the_first_lines_do_not_wait_for_the_last_one() {
    let source = Source {
        path: Path::new("a.rs"),
        first_line: "",
    };
    let sent = Cell::new(0);
    let lines = (0..3).map(|index| {
        assert!(index < 2 || sent.get() > 0, "nothing was sent");
        sleep(BATCH_TIME);
        "let a;"
    });
    let scheme = Scheme::named("GitHub").expect("it exists");
    highlight(source, lines, scheme, &Cancel::default(), |batch| {
        sent.set(sent.get() + batch.len());
    });
    assert_eq!(sent.get(), 3);
}

#[test]
fn whoever_wrote_the_syntaxes_is_named_with_the_licence() {
    let text = crate::acknowledgements();
    for expected in ["Permission is hereby granted", "Copyright"] {
        assert!(text.contains(expected), "{expected} is not in {text:.200}");
    }
}
