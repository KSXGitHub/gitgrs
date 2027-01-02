use crate::{Bounded, Files, Preferences, Stored, StoredPath, ThemeChoice};
use pretty_assertions::assert_eq;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};
use tempfile::TempDir;

mod failure;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
struct Words {
    words: Vec<String>,
}

fn directory() -> TempDir {
    tempfile::tempdir().expect("make a directory")
}

fn load(file: &Path) -> Stored<Words> {
    let (stored, error) = Stored::load(file.to_owned());
    assert!(error.is_none(), "{error:?}");
    stored
}

fn add(word: &'static str) -> impl Fn(&mut Words) + Send + 'static {
    move |words: &mut Words| words.words.push(word.to_owned())
}

#[test]
fn a_change_is_seen_at_once_and_saved_later() {
    let directory = directory();
    let file = directory.path().join("new/words.toml");
    let stored = load(&file);
    let before = stored.get();
    stored.update(add("a"));
    assert_eq!(
        (before.words.len(), &*stored.get().words),
        (0, &["a".to_owned()][..]),
    );
    assert!(!stored.is_saved() && !file.exists());
    stored.save().expect("save the file");
    assert!(stored.is_saved());
    assert_eq!(load(&file).get(), stored.get());
}

#[test]
fn a_change_that_cannot_be_saved_is_not_tried_again() {
    let directory = directory();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, "a file where the directory belongs").expect("write it");
    let stored = load(&directory.path().join("words.toml"));
    let stored = Stored {
        file: blocked.join("words.toml"),
        ..stored
    };
    stored.update(add("a"));
    stored.save().expect_err("there is no such directory");
    assert!(stored.is_saved());
    assert_eq!(stored.get().words, ["a"]);
}

#[test]
fn changes_of_two_processes_are_both_kept() {
    let directory = directory();
    let file = directory.path().join("words.toml");
    let (one, two) = (load(&file), load(&file));
    one.update(add("one"));
    two.update(add("two"));
    one.save().expect("save the file");
    two.save().expect("save the file");
    assert_eq!(load(&file).get().words, ["one", "two"]);
}

#[test]
fn many_savers_lose_nothing() {
    let directory = directory();
    let file = directory.path().join("words.toml");
    let save = || {
        let stored = load(&file);
        for _ in 0..5 {
            stored.update(add("x"));
            stored.save().expect("save the file");
        }
    };
    thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(save);
        }
    });
    assert_eq!(load(&file).get().words.len(), 40);
}

#[test]
fn a_broken_file_is_reported_and_kept() {
    let directory = directory();
    let file = directory.path().join("words.toml");
    fs::write(&file, "words = 5").expect("write the file");
    let (stored, error) = Stored::<Words>::load(file.clone());
    let error = error.expect("it is broken").to_string();
    assert!(error.starts_with(&*file.to_string_lossy()), "{error}");
    assert_eq!(*stored.get(), Words::default());
    stored.save().expect("there is nothing to save");
    assert_eq!(
        fs::read_to_string(&file).expect("read the file"),
        "words = 5",
    );
    stored.update(add("a"));
    stored.save().expect("save the file");
    assert_eq!(load(&file).get().words, ["a"]);
    let broken = fs::read_to_string(file.with_added_extension("broken"));
    assert_eq!(broken.expect("read the copy"), "words = 5");
}

#[test]
fn every_broken_file_is_kept() {
    let directory = directory();
    let file = directory.path().join("words.toml");
    for content in ["words = 1", "words = 2", "words = 3"] {
        fs::write(&file, content).expect("write the file");
        let (stored, _) = Stored::<Words>::load(file.clone());
        stored.update(add("a"));
        stored.save().expect("save the file");
    }
    let copies = ["broken", "broken.1", "broken.2"].map(|name| {
        let copy = file.with_added_extension(name);
        fs::read_to_string(copy).expect("read the copy")
    });
    assert_eq!(copies, ["words = 1", "words = 2", "words = 3"]);
}

fn mode(path: &Path) -> u32 {
    let permissions = path.metadata().expect("look at the file").permissions();
    permissions.mode() & 0o777
}

#[test]
fn a_file_keeps_its_mode() {
    let directory = directory();
    let file = directory.path().join("words.toml");
    fs::write(&file, "words = []").expect("write the file");
    for expected in [0o600, 0o664] {
        let permissions = fs::Permissions::from_mode(expected);
        fs::set_permissions(&file, permissions).expect("set the mode");
        let stored = load(&file);
        stored.update(add("a"));
        stored.save().expect("save the file");
        assert_eq!(mode(&file), expected);
    }
}

#[test]
fn what_is_new_is_for_the_user_alone() {
    let directory = directory();
    let parent = directory.path().join("state");
    let file = parent.join("gitgrs/words.toml");
    let stored = load(&file);
    stored.update(add("a"));
    stored.save().expect("save the file");
    let modes = [&parent, &parent.join("gitgrs"), &file].map(|path| mode(path));
    assert_eq!(modes, [0o700, 0o700, 0o600]);
}

#[test]
fn a_linked_file_stays_a_link() {
    let directory = directory();
    let (file, target) = (
        directory.path().join("link"),
        directory.path().join("target"),
    );
    fs::write(&target, "words = []").expect("write the file");
    symlink(&target, &file).expect("link the file");
    let stored = load(&file);
    stored.update(add("a"));
    stored.save().expect("save the file");
    assert!(file.is_symlink());
    assert_eq!(load(&target).get().words, ["a"]);
}

#[test]
fn a_file_that_cannot_be_written_is_an_error() {
    let directory = directory();
    let blocker = directory.path().join("file");
    fs::write(&blocker, "").expect("write the file");
    let (stored, error) = Stored::<Words>::load(blocker.join("words.toml"));
    assert!(error.is_some());
    stored.update(add("a"));
    assert!(stored.save().is_err());
}

#[test]
fn a_path_survives_whatever_its_bytes() {
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    struct Paths {
        paths: Vec<StoredPath>,
    }
    let path = |bytes| StoredPath(PathBuf::from(OsStr::from_bytes(bytes)));
    let paths = Paths {
        paths: vec![path("/a/ế".as_bytes()), path(b"/a/\xff\x00")],
    };
    let text = toml::to_string(&paths).expect("write the paths");
    assert!(text.contains(r#""/a/ế""#), "{text}");
    assert_eq!(
        toml::from_str::<Paths>(&text).expect("read the paths"),
        paths,
    );
}

#[test]
fn every_file_is_saved() {
    let directory = directory();
    let (files, errors) = Files::in_directory(directory.path());
    assert!(errors.is_empty() && files.is_saved());
    files
        .preferences
        .update(|preferences| preferences.interface.theme = ThemeChoice::Dark);
    files
        .projects
        .update(|projects| projects.touch(Path::new("/a"), 1));
    files.window.update(|window| window.is_maximized = true);
    files.commit.update(|commit| commit.sign = true);
    files
        .inputs
        .update(|inputs| inputs.remember("a".to_owned(), "b"));
    assert!(!files.is_saved());
    files.save().expect("save the files");
    assert!(files.is_saved());
    let (again, errors) = Files::in_directory(directory.path());
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(again.preferences.get(), files.preferences.get());
    assert_eq!(again.projects.get(), files.projects.get());
    assert_eq!(again.window.get(), files.window.get());
    assert_eq!(again.commit.get(), files.commit.get());
    assert_eq!(again.inputs.get(), files.inputs.get());
}

#[test]
fn a_number_out_of_bounds_is_moved_to_the_nearest() {
    let text = "[diff.text]\ncontext-lines = 99\ntab-width = 0";
    let preferences: Preferences = toml::from_str(text).expect("read the preferences");
    assert_eq!(preferences.diff.text.context_lines, Bounded::new(12));
    assert_eq!(preferences.diff.text.tab_width, Bounded::new(1));
    assert!(!preferences.diff.text.wrap);
}

#[test]
fn a_preference_that_this_version_does_not_know_is_passed_over() {
    let text = "[general]\nsmart-push = true\nshow-column-headers = true";
    let preferences: Preferences = toml::from_str(text).expect("read the preferences");
    assert!(preferences.general.show_column_headers);
}

#[test]
fn defaults_survive_a_round_trip() {
    let preferences = Arc::new(Preferences::default());
    let text = toml::to_string_pretty(&*preferences).expect("write the preferences");
    let again: Preferences = toml::from_str(&text).expect("read the preferences");
    assert_eq!(again, *preferences);
}
