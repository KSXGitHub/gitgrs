use crate::{Trash, TrashError, make_private, move_to, note, store, top_of_disk, trash_at};
use gitgrs_fixture::Fixture;
use jiff::{ZonedDateTime, civil::date};
use pretty_assertions::assert_eq;
use rustix::process::getuid;
use std::{
    fs::{self, Permissions},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
};

fn user() -> u32 {
    getuid().as_raw()
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).expect("set the permissions");
}

fn mode(path: &Path) -> u32 {
    let metadata = fs::metadata(path).expect("look at the directory");
    metadata.permissions().mode() & 0o777
}

#[test]
fn a_directory_moves_with_a_note_of_where_it_was() {
    let fixture = Fixture::empty_directory();
    fixture.write("one two/file", "content");
    let trash = Trash::new(fixture.join("data/Trash"));
    trash.put(&fixture.join("one two")).expect("move it");
    assert!(!fixture.join("one two").exists());
    assert_eq!(fixture.read("data/Trash/files/one two/file"), b"content");
    let note = fixture.read("data/Trash/info/one two.trashinfo");
    let note = String::from_utf8(note).expect("a text");
    let place = fs::canonicalize(fixture.path()).expect("find the directory");
    let expected = format!("[Trash Info]\nPath={}/one%20two\n", place.display());
    assert!(note.starts_with(&expected), "{note}");
    assert_eq!(mode(&fixture.join("data/Trash")), 0o700);
    assert_eq!(mode(&fixture.join("data/Trash/files")), 0o700);
}

#[test]
fn files_of_the_same_name_are_all_kept() {
    let fixture = Fixture::empty_directory();
    let trash = Trash::new(fixture.join("Trash"));
    // Something without a note, which another program may have left.
    fixture.write("Trash/files/a.2", "stray");
    for content in ["1", "2", "3"] {
        fixture.write("a", content);
        trash.put(&fixture.join("a")).expect("move it");
    }
    for (name, content) in [("a", "1"), ("a.2", "stray"), ("a.3", "2"), ("a.4", "3")] {
        let kept = fixture.read(format!("Trash/files/{name}"));
        assert_eq!(kept, content.as_bytes(), "{name}");
    }
    let notes = fs::read_dir(fixture.join("Trash/info")).expect("list the notes");
    assert_eq!(notes.count(), 3);
}

#[test]
fn a_link_moves_without_what_it_points_at() {
    let fixture = Fixture::empty_directory();
    fixture.write("real/file", "");
    symlink(fixture.join("real"), fixture.join("link")).expect("make a link");
    let trash = Trash::new(fixture.join("Trash"));
    trash.put(&fixture.join("link")).expect("move it");
    assert!(fixture.join("Trash/files/link").is_symlink());
    assert!(fixture.join("real/file").exists());
}

#[test]
fn a_failure_leaves_no_note() {
    let fixture = Fixture::empty_directory();
    let trash = Trash::new(fixture.join("Trash"));
    assert!(trash.put(&fixture.join("gone")).is_err());
    let notes = fs::read_dir(fixture.join("Trash/info")).expect("list the notes");
    assert_eq!(notes.count(), 0);
    let nameless = trash.put(Path::new("/"));
    assert!(
        matches!(nameless, Err(TrashError::Nameless)),
        "{nameless:?}",
    );
}

#[test]
fn a_move_replaces_nothing() {
    let fixture = Fixture::empty_directory();
    fixture.write("one", "1");
    fixture.write("two", "2");
    let refused = move_to(&fixture.join("one"), &fixture.join("two"));
    let kind = refused.map_err(|error| error.kind());
    assert_eq!(kind, Err(io::ErrorKind::AlreadyExists));
    assert_eq!(fixture.read("two"), b"2");
}

/// On another disk, the note says where the file was on that disk.
#[test]
fn a_disk_has_a_trash_for_each_user() {
    let fixture = Fixture::empty_directory();
    let own = fixture.join(format!(".Trash-{}", user()));
    assert_eq!(trash_at(fixture.path(), user()).ok(), Some(own.clone()));
    assert_eq!(mode(&own), 0o700);
    fixture.write("sub/file", "1");
    let path = fixture.join("sub/file");
    let text = note(Path::new("sub/file"), &ZonedDateTime::now());
    store(&own, &path, &text).expect("move it");
    let note = fs::read_to_string(own.join("info/file.trashinfo")).expect("read the note");
    assert!(note.contains("\nPath=sub/file\n"), "{note}");

    fs::create_dir(fixture.join(".Trash")).expect("make a directory");
    set_mode(&fixture.join(".Trash"), 0o777);
    assert_eq!(trash_at(fixture.path(), user()).ok(), Some(own));
    set_mode(&fixture.join(".Trash"), 0o1777);
    let common = fixture.join(format!(".Trash/{}", user()));
    assert_eq!(trash_at(fixture.path(), user()).ok(), Some(common));
}

#[test]
fn a_directory_that_others_control_is_no_trash() {
    let fixture = Fixture::empty_directory();
    fixture.write("open/file", "");
    set_mode(&fixture.join("open"), 0o777);
    fixture.write("private/file", "");
    set_mode(&fixture.join("private"), 0o700);
    symlink(fixture.join("private"), fixture.join("link")).expect("make a link");
    for (name, user) in [("open", user()), ("link", user()), ("private", user() + 1)] {
        let refused = make_private(&fixture.join(name), user);
        assert!(matches!(refused, Err(TrashError::Unsafe(_))), "{name}");
    }
    make_private(&fixture.join("private"), user()).expect("accept it");
}

#[test]
fn the_top_of_a_disk_is_where_it_is_mounted() {
    let device = |path: &str| fs::metadata(path).expect("look at it").dev();
    assert_eq!(top_of_disk(Path::new("/"), device("/")), Path::new("/"));
    if device("/proc") != device("/") {
        let inside = Path::new("/proc/self");
        assert_eq!(top_of_disk(inside, device("/proc")), Path::new("/proc"));
    }
}

#[test]
fn a_note_is_plain_text_whatever_the_name_is() {
    let now = date(2026, 3, 4).at(5, 6, 7, 0).in_tz("UTC");
    let note = note(Path::new("/a b/ü%\n~.git"), &now.expect("a time"));
    let expected = "[Trash Info]\nPath=/a%20b/%C3%BC%25%0A~.git\n\
         DeletionDate=2026-03-04T05:06:07\n";
    assert_eq!(note, expected);
}
