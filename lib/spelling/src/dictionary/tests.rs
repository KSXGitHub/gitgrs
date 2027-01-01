use super::{Dictionary, MOST_BYTES, UnusableDictionary, read};
use crate::{Installed, Places};
use pretty_assertions::assert_eq;
use std::fs::{self, File};
use tempfile::TempDir;

const RULES: &str = "SET UTF-8\nTRY esianrtolcdugmphbyfvkw\nSFX S Y 1\nSFX S 0 s .\n";
const WORDS: &str = "6\ncommit/S\nmessage/S\nword/S\ndon't\ncafé\nParis\n";

/// A dictionary of these files. They go away with the directory.
fn install(rules: &[u8], words: &[u8]) -> (TempDir, Installed) {
    let directory = TempDir::new().expect("make a directory");
    fs::write(directory.path().join("xx.aff"), rules).expect("write the rules");
    fs::write(directory.path().join("xx.dic"), words).expect("write the words");
    let installed = Places::new(vec![directory.path().to_owned()], None).installed();
    let installed = installed.into_iter().next().expect("it is installed");
    (directory, installed)
}

fn load(rules: &[u8], words: &[u8]) -> Result<Dictionary, UnusableDictionary> {
    let (_directory, installed) = install(rules, words);
    Dictionary::load(&installed)
}

fn small() -> Dictionary {
    load(RULES.as_bytes(), WORDS.as_bytes()).expect("load the dictionary")
}

#[test]
fn a_word_is_known_with_its_endings() {
    let dictionary = small();
    for word in ["commit", "commits", "Commits", "don't", "don’t", "Paris"] {
        assert!(dictionary.knows(word), "{word}");
    }
    for word in ["comit", "commitss", "paris", "dont"] {
        assert!(!dictionary.knows(word), "{word}");
    }
}

#[test]
fn letters_may_be_written_in_parts() {
    assert!(small().knows("cafe\u{301}"));
}

#[test]
fn the_best_suggestions_come_first() {
    let dictionary = small();
    assert_eq!(
        dictionary.suggest("comit", 5).first().map(String::as_str),
        Some("commit"),
    );
    assert_eq!(dictionary.suggest("comit", 0), [""; 0]);
}

#[test]
fn what_is_too_long_for_a_word_is_left_alone() {
    let dictionary = small();
    let long = "x".repeat(1 << 20);
    assert!(dictionary.knows(&long));
    assert_eq!(dictionary.suggest(&long, 5), [""; 0]);
}

#[test]
fn a_word_of_a_hundred_letters_is_still_looked_up() {
    let (most, more) = ("x".repeat(100), "x".repeat(101));
    let words = format!("2\n{}y\n{most}y\n", "x".repeat(99));
    let dictionary = load(RULES.as_bytes(), words.as_bytes()).expect("load the dictionary");
    assert!(!dictionary.knows(&most));
    assert!(dictionary.knows(&more));
    assert!(!dictionary.suggest(&most, 5).is_empty());
    assert_eq!(dictionary.suggest(&more, 5), [""; 0]);
}

/// The files are holes, which take no space on the disk.
#[test]
fn a_file_that_is_too_large_is_refused() {
    let directory = TempDir::new().expect("make a directory");
    let path = directory.path().join("xx.dic");
    let file = File::create(&path).expect("make a file");
    file.set_len(MOST_BYTES).expect("make it large");
    let content = read(&path).expect("read the file");
    assert_eq!(content.len() as u64, MOST_BYTES);
    file.set_len(MOST_BYTES + 2).expect("make it larger");
    let error = read(&path).expect_err("refuse the file");
    assert!(matches!(error, UnusableDictionary::TooLarge(_)), "{error}");
}

#[test]
fn the_rules_name_the_encoding() {
    for (rules, words, known) in [
        (&b"SET ISO8859-1\n"[..], &b"1\ncaf\xe9\n"[..], "café"),
        (b"TRY abc\n", b"1\ncaf\xe9\n", "café"),
        (b"SET microsoft-cp1251\n", b"1\n\xec\xe8\xf0\n", "мир"),
        (b"SET KOI8-R\n", b"1\n\xcd\xc9\xd2\n", "мир"),
        (b"\xef\xbb\xbfSET UTF-8\n", "1\ncafé\n".as_bytes(), "café"),
    ] {
        let dictionary = load(rules, words).expect("load the dictionary");
        assert!(dictionary.knows(known), "{}", rules.escape_ascii());
    }
}

#[test]
fn a_dictionary_that_cannot_be_used_says_why() {
    let error = |rules: &str, words: &str| {
        let error = load(rules.as_bytes(), words.as_bytes()).err();
        error.expect("it is broken").to_string()
    };
    assert!(error("SET ISCII-DEVANAGARI\n", "1\na\n").contains("ISCII-DEVANAGARI"));
    let broken = error("SET UTF-8\nSFX A Y many\n", "1\na\n");
    assert!(broken.contains("the dictionary xx is broken"), "{broken}");
}
