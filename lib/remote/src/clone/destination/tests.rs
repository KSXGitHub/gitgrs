use super::Destination;
use crate::RemoteError;
use std::fs;
use tempfile::TempDir;

#[test]
fn what_was_made_is_removed_unless_it_is_kept() {
    let parent = TempDir::new().expect("a temporary directory");
    let outer = parent.path().join("outer");
    let path = outer.join("inner");
    let destination = Destination::claim(&path).expect("nothing is there");
    fs::create_dir_all(path.join("dir/dir")).expect("fill it");
    fs::write(path.join("dir/file"), "x").expect("fill it");
    drop(destination);
    assert!(!outer.exists());
    assert!(parent.path().exists());

    Destination::claim(&path).expect("nothing is there").keep();
    assert!(path.exists());
}

#[test]
fn an_empty_directory_is_emptied_again_and_stays() {
    let directory = TempDir::new().expect("a temporary directory");
    let destination = Destination::claim(directory.path()).expect("it is empty");
    fs::write(directory.path().join("file"), "x").expect("fill it");
    drop(destination);
    let mut entries = fs::read_dir(directory.path()).expect("the directory stays");
    assert!(entries.next().is_none());
}

#[test]
fn a_link_out_of_the_directory_is_removed_and_not_followed() {
    let elsewhere = TempDir::new().expect("a temporary directory");
    fs::write(elsewhere.path().join("precious"), "x").expect("write a file");
    let directory = TempDir::new().expect("a temporary directory");
    let destination = Destination::claim(directory.path()).expect("it is empty");
    std::os::unix::fs::symlink(elsewhere.path(), directory.path().join("link"))
        .expect("make a link");
    drop(destination);
    assert!(!directory.path().join("link").is_symlink());
    assert!(elsewhere.path().join("precious").exists());
}

#[test]
fn a_directory_with_something_in_it_is_refused_and_left_alone() {
    let directory = TempDir::new().expect("a temporary directory");
    let file = directory.path().join("file");
    fs::write(&file, "x").expect("write a file");
    let error = Destination::claim(directory.path())
        .err()
        .expect("not empty");
    assert!(
        matches!(&error, RemoteError::DestinationNotEmpty { path } if path == directory.path()),
        "{error:?}",
    );
    assert!(file.exists());
    let error = Destination::claim(&file).err().expect("not a directory");
    assert!(matches!(error, RemoteError::File { .. }), "{error:?}");
    assert!(file.exists());
}
