use super::{MOST_BYTES, fit, format_of, load};
use egui::vec2;
use gitgrs_fixture::Fixture;
use gitgrs_git::{FileChange, FileMode, FileVersion, Repository, Source};
use pretty_assertions::assert_eq;
use std::fs::File;

fn version(path: &str, mode: FileMode) -> FileVersion {
    FileVersion {
        path: path.into(),
        mode,
        source: Source::WorkDir,
    }
}

#[test]
fn only_a_file_with_a_known_name_is_a_picture() {
    let is_picture = |old: Option<(&str, FileMode)>, new: (&str, FileMode)| {
        let change = FileChange {
            old: old.map(|(path, mode)| version(path, mode)),
            new: Some(version(new.0, new.1)),
            is_copy: false,
        };
        format_of(&change).is_some()
    };
    assert!(is_picture(None, ("a.png", FileMode::Regular)));
    assert!(is_picture(
        Some(("a.png", FileMode::Regular)),
        ("a", FileMode::Executable),
    ));
    assert!(!is_picture(None, ("a.txt", FileMode::Regular)));
    assert!(!is_picture(None, ("a.png", FileMode::Symlink)));
    assert!(!is_picture(
        Some(("a.png", FileMode::Symlink)),
        ("a.png", FileMode::Regular),
    ));
}

#[test]
fn a_picture_gets_smaller_but_never_larger() {
    assert_eq!(fit(vec2(200.0, 100.0), 50.0), vec2(50.0, 25.0));
    assert_eq!(fit(vec2(20.0, 10.0), 50.0), vec2(20.0, 10.0));
}

/// The file takes no room on the disk, and reading it would take much in memory.
#[test]
fn a_file_with_too_many_bytes_is_not_read() {
    let fixture = Fixture::new();
    let file = File::create(fixture.join("a.png")).expect("create a file");
    file.set_len(MOST_BYTES + 1).expect("make it long");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let result = load(&repository, &version("a.png", FileMode::Regular));
    let reason = "The file is too large to be shown as a picture: 268435457 bytes.";
    let length = result.map(|bytes| bytes.len());
    assert_eq!(length, Err(reason.to_owned()));
}
