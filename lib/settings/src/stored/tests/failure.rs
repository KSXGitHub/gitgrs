use crate::stored::{StoreError, Stored};
use gitgrs_host::{FsCopy, FsCreate, FsLock, FsRename, FsSyncAll, delegate_to_host};
use pretty_assertions::assert_eq;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::Path,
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
    struct FullFile(File);
    impl Write for FullFile {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            match bytes {
                [first, _, ..] => self.0.write(&[*first]),
                _ => Err(ErrorKind::StorageFull.into()),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    delegate_to_host!(
        FullDisk: FsCanonicalize, FsCopy, FsCreateDirAll, FsReadToString, FsRemoveFile, FsRename,
    );
    impl FsCreate for FullDisk {
        type File = FullFile;

        fn create(path: &Path) -> io::Result<FullFile> {
            File::create(path).map(FullFile)
        }
    }
    impl FsLock for FullDisk {
        fn lock(_: &FullFile) -> io::Result<()> {
            Ok(())
        }
    }
    impl FsSyncAll for FullDisk {
        fn sync_all(_: &FullFile) -> io::Result<()> {
            Ok(())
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
        LateFailure: FsCanonicalize, FsCopy, FsCreate, FsCreateDirAll, FsLock, FsReadToString,
        FsRemoveFile, FsRename,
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
        RenamesNothing: FsCanonicalize, FsCopy, FsCreate, FsCreateDirAll, FsLock,
        FsReadToString, FsRemoveFile, FsSyncAll,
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
        CopiesHalf: FsCanonicalize, FsCreate, FsCreateDirAll, FsLock, FsReadToString,
        FsRemoveFile, FsRename, FsSyncAll,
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
        LocksNothing: FsCanonicalize, FsCopy, FsCreate, FsCreateDirAll, FsReadToString,
        FsRemoveFile, FsRename, FsSyncAll,
    );
    impl FsLock for LocksNothing {
        fn lock(_: &File) -> io::Result<()> {
            Err(ErrorKind::Unsupported.into())
        }
    }
    let (directory, stored) = changed(BEFORE);
    assert_untouched(stored.save_on::<LocksNothing>(), &directory, BEFORE);
}
