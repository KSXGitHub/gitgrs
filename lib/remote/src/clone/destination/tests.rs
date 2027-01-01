use super::Destination;
use crate::RemoteError;
use gitgrs_host::{FsCreateDir, FsRemoveFile};
use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};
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

#[test]
fn what_somebody_put_beside_it_stays() {
    let parent = TempDir::new().expect("a temporary directory");
    let outer = parent.path().join("outer");
    let destination = Destination::claim(&outer.join("inner")).expect("nothing is there");
    fs::write(outer.join("precious"), "x").expect("write a file");
    drop(destination);
    assert!(outer.join("precious").exists());
    assert!(!outer.join("inner").exists());
}

#[test]
fn a_directory_that_cannot_be_made_leaves_no_others_behind() {
    let parent = TempDir::new().expect("a temporary directory");
    // A name has at most 255 bytes.
    let path = parent.path().join("outer/inner").join("x".repeat(1000));
    let error = Destination::claim(&path)
        .err()
        .expect("the name is too long");
    assert!(
        matches!(&error, RemoteError::File { path: failed, .. } if *failed == path),
        "{error:?}",
    );
    assert!(!parent.path().join("outer").exists());
}

#[test]
fn a_directory_that_somebody_else_made_in_the_meantime_stays() {
    struct Outrun;
    impl FsCreateDir for Outrun {
        fn create_dir(path: &Path) -> io::Result<()> {
            fs::create_dir(path)?;
            Err(ErrorKind::AlreadyExists.into())
        }
    }
    let parent = TempDir::new().expect("a temporary directory");
    let path = parent.path().join("outer/inner");
    let destination = Destination::claim_on::<Outrun>(&path).expect("it is empty");
    fs::write(path.join("file"), "x").expect("fill it");
    drop(destination);
    let mut entries = fs::read_dir(&path).expect("the directory stays");
    assert!(entries.next().is_none());
}

#[test]
fn a_file_that_cannot_be_removed_does_not_keep_the_rest() {
    struct RemovesNoFile;
    impl FsRemoveFile for RemovesNoFile {
        fn remove_file(_: &Path) -> io::Result<()> {
            Err(ErrorKind::PermissionDenied.into())
        }
    }
    let directory = TempDir::new().expect("a temporary directory");
    let destination = Destination::claim(directory.path()).expect("it is empty");
    let path = |kind: &str, number: u8| directory.path().join(format!("{kind} {number}"));
    for number in 0..5 {
        fs::write(path("file", number), "x").expect("fill it");
        fs::create_dir(path("directory", number)).expect("fill it");
    }
    destination.remove_on::<RemovesNoFile>();
    for number in 0..5 {
        assert!(path("file", number).exists());
        assert!(!path("directory", number).exists());
    }
}
