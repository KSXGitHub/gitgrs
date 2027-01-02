use super::{ChangeError, Collision, Collisions, LocalChange, Unfinished, Unrestored};
use pretty_assertions::assert_eq;

fn message(paths: &[(&str, LocalChange)]) -> String {
    let collisions = paths.iter().map(|&(path, change)| Collision {
        path: path.into(),
        change,
    });
    let collisions = collisions.collect();
    Collisions { collisions }.to_string()
}

#[test]
fn collisions_tell_changed_files_from_untracked_ones() {
    let changed = [("a", LocalChange::Staged), ("b", LocalChange::Unstaged)];
    let untracked = [("c", LocalChange::Untracked)];
    let of_changed = "local changes would be overwritten: a, b";
    let of_untracked = "untracked files would be overwritten: c";
    assert_eq!(message(&changed), of_changed);
    assert_eq!(message(&untracked), of_untracked);
    let [one, two] = changed;
    let both = message(&[one, untracked[0], two]);
    assert_eq!(both, format!("{of_changed}; {of_untracked}"));
}

#[test]
fn a_long_list_of_collisions_is_cut_short() {
    let change = ("file", LocalChange::Unstaged);
    assert!(message(&[change; 10]).ends_with("file, file"));
    assert!(message(&[change; 12]).ends_with("file, file and 2 more"));
}

#[test]
fn an_operation_that_waits_says_what_to_do() {
    let error = ChangeError::Uncommitted {
        cause: Box::new(ChangeError::EmptyMessage),
        operation: Unfinished::CherryPick,
    };
    assert_eq!(
        error.to_string(),
        "the commit message is empty\n\n\
         Everything is staged, and the cherry-pick in progress has to be committed or aborted.",
    );
}

#[test]
fn everything_that_could_not_be_restored_is_named() {
    let unrestored = [("/a", None), ("/b", Some("/c"))].map(|(path, kept_as)| Unrestored {
        path: path.into(),
        kept_as: kept_as.map(Into::into),
        source: Box::new(ChangeError::Cancelled),
    });
    let error = ChangeError::NothingToStash.with_unrestored(unrestored.into());
    assert_eq!(
        error.to_string(),
        "there are no local changes to stash; /a could not be restored: cancelled, \
         /b could not be restored and is kept as /c: cancelled",
    );
}
