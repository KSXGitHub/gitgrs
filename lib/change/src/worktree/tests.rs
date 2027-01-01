use super::{Worktree, draft};
use crate::{
    ChangeError,
    testing::{new_fixture, open},
};
use gitgrs_fixture::Fixture;
use gitgrs_host::Host;
use gix::index::entry::Mode;
use pretty_assertions::assert_eq;
use std::{cell::Cell, fs, io, os::unix::fs::symlink};

fn worktree(fixture: &Fixture) -> Worktree {
    Worktree::of(&open(fixture).local()).unwrap()
}

/// Git reads `.gitmodules` from the working directory, and a link could lead it
/// anywhere.
#[test]
fn a_list_of_submodules_is_no_link() {
    let worktree = worktree(&new_fixture());
    let path = ".gitmodules".into();
    worktree.check_name(&path, Mode::FILE).unwrap();
    let refused = worktree.check_name(&path, Mode::SYMLINK);
    assert!(matches!(refused, Err(ChangeError::ForbiddenPath(_))));
    let below = ".gitmodules/link".into();
    worktree.check_name(&below, Mode::SYMLINK).unwrap();
}

/// The user can put a link there after the plan was made.
#[test]
fn nothing_is_written_through_a_link_to_a_directory() {
    let fixture = new_fixture();
    let outside = Fixture::empty_directory();
    symlink(outside.path(), fixture.join("link")).unwrap();
    let path = "link/file".into();
    let outcome = worktree(&fixture).write::<Host>(&path, Mode::FILE, &mut &b"1"[..]);
    assert!(
        matches!(&outcome, Err(ChangeError::ContentMoved(path)) if *path == "link".into()),
        "{}",
        outcome.is_ok(),
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}

#[test]
fn a_draft_gets_another_name_if_its_name_is_taken() {
    let attempts = Cell::new(0);
    let directory = Fixture::empty_directory();
    let (_draft, ()) = draft::<Host, _>(directory.path(), |_| {
        attempts.set(attempts.get() + 1);
        match attempts.get() {
            1 => Err(io::ErrorKind::AlreadyExists.into()),
            _ => Ok(()),
        }
    })
    .unwrap();
    assert_eq!(attempts.get(), 2);
}
