use super::{Collision, Collisions, LocalChange};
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
