use super::delete_repository;
use gitgrs_fixture::Fixture;
use gitgrs_git::looks_like_repository;
use std::{cell::Cell, fs, os::unix::fs::symlink};

/// Stop a deletion before each of its steps, and then delete the rest.
fn stop_everywhere(arguments: &[&str]) {
    for steps in 0_usize.. {
        let fixture = Fixture::empty_directory();
        let init = ["init", "--quiet"].iter().chain(arguments).chain(&["one"]);
        fixture.git(init);
        fixture.write("one/a/b/c", "");
        fixture.write("one/z", "");
        let path = fixture.join("one");
        let left = Cell::new(steps);
        let goes_on = || left.replace(left.get().saturating_sub(1)) > 0;
        if delete_repository(&path, &goes_on).is_ok() {
            assert!(!path.exists());
            assert!(steps > 10, "it stopped only {steps} times");
            return;
        }
        assert!(looks_like_repository(&path), "after {steps} steps");
        delete_repository(&path, &|| true).expect("delete the rest");
        assert!(!path.exists());
    }
}

#[test]
fn what_is_left_of_a_repository_can_be_deleted() {
    stop_everywhere(&[]);
}

#[test]
fn what_is_left_of_a_bare_repository_can_be_deleted() {
    stop_everywhere(&["--bare"]);
}

#[test]
fn links_are_deleted_and_not_followed() {
    let fixture = Fixture::empty_directory();
    fixture.write("other/file", "");
    fixture.write("one/HEAD", "");
    for link in ["one/link", "one/objects", "one/refs"] {
        symlink(fixture.join("other"), fixture.join(link)).expect("make a link");
    }
    delete_repository(&fixture.join("one"), &|| true).expect("delete the directory");
    assert!(!fixture.join("one").exists());
    assert!(fixture.join("other/file").exists());
    symlink(fixture.join("other"), fixture.join("link")).expect("make a link");
    let refused = delete_repository(&fixture.join("link"), &|| true);
    assert!(refused.is_err() && fs::exists(fixture.join("other/file")).unwrap_or(false));
}
