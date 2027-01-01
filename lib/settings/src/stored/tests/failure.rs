use crate::stored::{StoreError, Stored};
use gitgrs_host::{FsCopy, FsLock, FsOpen, FsRename, FsSyncAll, Host, delegate_to_host};
use pretty_assertions::assert_eq;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use tempfile::TempDir;

type Ages = BTreeMap<String, u8>;

const BEFORE: &str = "old = 1\n";
const BROKEN: &str = "old = [";

/// A file that says something, and a change to it that is not saved yet.
fn changed(content: &str) -> (TempDir, Stored<Ages>) {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("ages.toml");
    fs::write(&file, content).unwrap();
    let (stored, _) = Stored::<Ages>::load(file);
    stored.update(|ages| {
        ages.insert("new".to_owned(), 2);
    });
    (directory, stored)
}

/// The file is as it was, and nothing half written is beside it.
fn assert_untouched(result: Result<(), StoreError>, directory: &TempDir, content: &str) {
    result.expect_err("saving has to fail");
    let file = directory.path().join("ages.toml");
    assert_eq!(fs::read_to_string(&file).unwrap(), content);
    assert!(!file.with_added_extension("new").exists());
}

/// A broken file stays as it is, so that it needs no copy.
#[test]
fn a_full_disk_leaves_the_file_alone() {
    struct FullDisk;
    delegate_to_host!(
        FullDisk: FsCanonicalize, FsCopy, FsLock, FsReadToString, FsRemoveFile, FsRename, FsSyncAll,
    );
    impl FsOpen for FullDisk {
        fn open(options: &OpenOptions, path: &Path) -> io::Result<File> {
            Host::open(options, path)?;
            options.open("/dev/full")
        }
    }
    let (directory, stored) = changed(BEFORE);
    assert_untouched(stored.save_on::<FullDisk>(), &directory, BEFORE);
    let (directory, stored) = changed(BROKEN);
    assert_untouched(stored.save_on::<FullDisk>(), &directory, BROKEN);
    assert!(!directory.path().join("ages.toml.broken").exists());
}

/// A disk may accept what is written and only say later that it has failed.
#[test]
fn a_file_that_did_not_reach_the_disk_does_not_replace_the_old_one() {
    struct LateFailure;
    delegate_to_host!(
        LateFailure: FsCanonicalize, FsCopy, FsLock, FsOpen, FsReadToString, FsRemoveFile, FsRename,
    );
    impl FsSyncAll for LateFailure {
        fn sync_all(_: &File) -> io::Result<()> {
            Err(ErrorKind::QuotaExceeded.into())
        }
    }
    let (directory, stored) = changed(BEFORE);
    assert_untouched(stored.save_on::<LateFailure>(), &directory, BEFORE);
}

#[test]
fn a_file_that_cannot_be_replaced_is_left_alone() {
    struct RenamesNothing;
    delegate_to_host!(
        RenamesNothing: FsCanonicalize, FsCopy, FsLock, FsOpen, FsReadToString, FsRemoveFile,
        FsSyncAll,
    );
    impl FsRename for RenamesNothing {
        fn rename(_: &Path, _: &Path) -> io::Result<()> {
            Err(ErrorKind::PermissionDenied.into())
        }
    }
    let (directory, stored) = changed(BEFORE);
    assert_untouched(stored.save_on::<RenamesNothing>(), &directory, BEFORE);
}

#[test]
fn a_broken_file_is_not_replaced_without_a_copy_of_it() {
    struct CopiesHalf;
    delegate_to_host!(
        CopiesHalf: FsCanonicalize, FsLock, FsOpen, FsReadToString, FsRemoveFile, FsRename,
        FsSyncAll,
    );
    impl FsCopy for CopiesHalf {
        fn copy(_: &Path, to: &Path) -> io::Result<u64> {
            fs::write(to, "old")?;
            Err(ErrorKind::StorageFull.into())
        }
    }
    let (directory, stored) = changed(BROKEN);
    assert_untouched(stored.save_on::<CopiesHalf>(), &directory, BROKEN);
    assert!(!directory.path().join("ages.toml.broken").exists());
}

/// Without the lock another process could write at the same time.
#[test]
fn nothing_is_written_without_the_lock() {
    struct LocksNothing;
    delegate_to_host!(
        LocksNothing: FsCanonicalize, FsCopy, FsOpen, FsReadToString, FsRemoveFile, FsRename,
        FsSyncAll,
    );
    impl FsLock for LocksNothing {
        fn lock(_: &File) -> io::Result<()> {
            Err(ErrorKind::Unsupported.into())
        }
    }
    let (directory, stored) = changed(BEFORE);
    assert_untouched(stored.save_on::<LocksNothing>(), &directory, BEFORE);
}

/// The last thing that the program does is to save, and a window may have begun to do so just
/// before it closed.
#[test]
fn saving_waits_for_what_another_thread_is_writing() {
    static IS_WRITING: AtomicBool = AtomicBool::new(false);
    struct SlowDisk;
    delegate_to_host!(
        SlowDisk: FsCanonicalize, FsCopy, FsLock, FsOpen, FsReadToString, FsRemoveFile, FsRename,
    );
    impl FsSyncAll for SlowDisk {
        fn sync_all(file: &File) -> io::Result<()> {
            IS_WRITING.store(true, Ordering::Release);
            thread::sleep(Duration::from_millis(200));
            Host::sync_all(file)
        }
    }
    let (directory, stored) = changed(BEFORE);
    thread::scope(|scope| {
        let window = scope.spawn(|| stored.save_on::<SlowDisk>());
        while !IS_WRITING.load(Ordering::Acquire) {
            thread::yield_now();
        }
        stored.save().unwrap();
        let content = fs::read_to_string(directory.path().join("ages.toml")).unwrap();
        assert_eq!(content, "new = 2\nold = 1\n");
        window.join().unwrap().unwrap();
    });
}
