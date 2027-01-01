use super::Change;
use gitgrs_git::Location;
use notify::{
    Event, EventKind,
    event::{AccessKind, Flag, ModifyKind},
};
use std::path::PathBuf;

const REFS: Change = Change {
    refs: true,
    index: false,
};
const INDEX: Change = Change {
    refs: false,
    index: true,
};
const MODIFIED: EventKind = EventKind::Modify(ModifyKind::Any);

fn location() -> Location {
    Location {
        git_dir: PathBuf::from("/repo/.git/worktrees/linked"),
        common_dir: PathBuf::from("/repo/.git"),
        work_dir: None,
    }
}

fn change(kind: EventKind, path: &str) -> Change {
    Change::of(Ok(Event::new(kind).add_path(path.into())), &location())
}

#[test]
fn a_file_says_what_has_changed() {
    for (path, expected) in [
        ("/repo/.git/refs/heads/main", REFS),
        ("/repo/.git/packed-refs", REFS),
        ("/repo/.git/config", REFS),
        ("/repo/.git/worktrees/linked/HEAD", Change::EVERYTHING),
        ("/repo/.git/worktrees/linked/index", INDEX),
        ("/repo/.git/worktrees/linked/MERGE_HEAD", INDEX),
        ("/repo/.git/index.lock", Change::default()),
        ("/repo/.git/refs/heads/main.lock", Change::default()),
        ("/repo/.git/COMMIT_EDITMSG", Change::default()),
        ("/repo/file", Change::default()),
    ] {
        assert_eq!(change(MODIFIED, path), expected, "{path}");
    }
}

#[test]
fn reading_a_file_changes_nothing() {
    let reading = EventKind::Access(AccessKind::Any);
    assert!(change(reading, "/repo/.git/packed-refs").is_empty());
}

#[test]
fn what_was_missed_could_be_anything() {
    let overflow = Event::new(EventKind::Other).set_flag(Flag::Rescan);
    assert_eq!(Change::of(Ok(overflow), &location()), Change::EVERYTHING);
    let failure = notify::Error::generic("lost");
    assert_eq!(Change::of(Err(failure), &location()), Change::EVERYTHING);
}
