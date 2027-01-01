use super::{Existing, write_file};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs, io,
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
};

fn write(fixture: &Fixture, name: &str, existing: Existing) -> io::Result<()> {
    write_file(&fixture.join(name), existing, |output| {
        output.write_all(b"new")
    })
}

#[test]
fn a_file_is_replaced_only_on_demand() {
    let fixture = Fixture::empty_directory();
    write(&fixture, "file", Existing::Keep).expect("write a new file");
    assert_eq!(fixture.read("file"), b"new");
    fixture.write("file", "old");
    let refused = write(&fixture, "file", Existing::Keep).expect_err("refuse");
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fixture.read("file"), b"old");
    write(&fixture, "file", Existing::Replace).expect("replace the file");
    assert_eq!(fixture.read("file"), b"new");
}

#[test]
fn a_replaced_file_keeps_its_link_and_its_permissions() {
    let fixture = Fixture::empty_directory();
    fixture.write("real", "old");
    let private = fs::Permissions::from_mode(0o600);
    fs::set_permissions(fixture.join("real"), private).expect("set the permissions");
    symlink("real", fixture.join("link")).expect("make a link");
    write(&fixture, "link", Existing::Replace).expect("replace the file");
    assert!(fixture.join("link").is_symlink());
    assert_eq!(fixture.read("real"), b"new");
    let mode = fs::metadata(fixture.join("real")).expect("look at the file");
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_failure_leaves_nothing_behind() {
    let fixture = Fixture::empty_directory();
    fixture.write("file", "old");
    let failed = write_file(&fixture.join("file"), Existing::Replace, |output| {
        output.write_all(b"half")?;
        Err(io::ErrorKind::StorageFull.into())
    });
    assert!(failed.is_err());
    assert_eq!(fixture.read("file"), b"old");
    let left = fs::read_dir(fixture.path()).expect("read the directory");
    assert_eq!(left.count(), 1);
}
