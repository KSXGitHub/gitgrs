use super::{KeepFiles, keep_files};
use std::{collections::HashSet, fs};
use tempfile::TempDir;

#[test]
fn only_what_the_library_left_behind_is_removed() {
    let directory = TempDir::new().expect("a temporary directory");
    let write = |name: &str, content: &str| {
        let path = directory.path().join(name);
        fs::write(&path, content).expect("write a file");
        path
    };
    let before = write("pack-1.keep", "");
    let known = KeepFiles::of(directory.path().to_owned());
    write("pack-2.keep", "");
    let pack = write("pack-2.pack", "");
    let by_git = write("pack-3.keep", "receive-pack 7 on host");
    known.remove_new();
    let left = keep_files(directory.path()).collect::<HashSet<_>>();
    assert_eq!(left, HashSet::from([before, by_git]));
    assert!(pack.exists());
}
