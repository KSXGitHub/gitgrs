use super::open_regular_file;
use crate::{GitError, Repository};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs,
    io::{self, Read},
    os::unix::{fs::symlink, net::UnixListener},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

#[test]
fn a_regular_file_is_read() {
    let directory = Fixture::empty_directory();
    directory.write("file", "text");
    let mut text = String::new();
    let mut file = open_regular_file(&directory.join("file")).expect("open the file");
    file.read_to_string(&mut text).expect("read the file");
    assert_eq!(text, "text");
}

#[test]
fn nothing_else_is_opened() {
    let directory = Fixture::empty_directory();
    directory.write("file", "text");
    directory.make_pipe("pipe");
    symlink("file", directory.join("link")).expect("make a link");
    let _socket = UnixListener::bind(directory.join("socket")).expect("make a socket");
    for name in ["pipe", "link", "socket", "."] {
        let result = open_regular_file(&directory.join(name));
        assert!(matches!(result, Err(GitError::Irregular(_))), "{name}");
    }
    assert!(matches!(
        open_regular_file(Path::new("/dev/null")),
        Err(GitError::Irregular(_)),
    ));
    let missing = open_regular_file(&directory.join("missing"));
    let Err(GitError::File { source, .. }) = missing else {
        panic!("{missing:?}");
    };
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
}

/// Another program puts something else in the place of the file, and the file back, all the
/// time.
#[test]
fn what_comes_at_the_last_moment_is_not_opened() {
    let directory = Fixture::empty_directory();
    directory.make_pipe("pipe");
    directory.write("secret", "secret");
    directory.write("file", "text");
    symlink("secret", directory.join("link")).expect("make a link");
    let names = ["path", "pipe", "link", "file", "spare"];
    let [path, pipe, link, file, spare] = names.map(|name| directory.join(name));
    fs::hard_link(&file, &path).expect("make a name");
    let is_over = AtomicBool::new(false);
    let swap = || {
        while !is_over.load(Ordering::Relaxed) {
            for other in [&pipe, &file, &link, &file] {
                fs::hard_link(other, &spare).expect("make a name");
                fs::rename(&spare, &path).expect("take the place");
                // A name for the same file stays.
                let _ = fs::remove_file(&spare);
            }
        }
    };
    let read = |_| {
        let file = open_regular_file(&path).ok()?;
        Some(io::read_to_string(file).expect("read the file"))
    };
    let texts = thread::scope(|scope| {
        scope.spawn(swap);
        let texts: Vec<_> = (0..20_000).map(read).collect();
        is_over.store(true, Ordering::Relaxed);
        texts
    });
    assert!(texts.contains(&None), "only the file was there");
    assert!(texts.into_iter().flatten().all(|text| text == "text"));
}

/// Nothing would say why the window does not go on.
#[test]
fn a_pipe_with_a_name_of_git_is_an_error() {
    for name in [".gitattributes", ".gitignore", ".gitmodules"] {
        let fixture = Fixture::new();
        fixture.make_pipe(name);
        let repository = Repository::open(fixture.path()).expect("open the repository");
        for result in [
            repository.status(&Cancel::default()).map(drop),
            repository.content_reader().map(drop),
            repository
                .text_encoding(&"file".into(), b"caf\xe9")
                .map(drop),
            repository.submodules().map(drop),
            repository.open_submodule(&"module".into()).map(drop),
        ] {
            assert!(matches!(result, Err(GitError::Irregular(_))), "{name}");
        }
    }
}
