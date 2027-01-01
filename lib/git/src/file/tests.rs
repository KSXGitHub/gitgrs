use super::{ChangeKind, FileChange, FileMode, FileVersion, Source};
use pretty_assertions::assert_eq;

fn version(path: &str, mode: FileMode) -> Option<FileVersion> {
    Some(FileVersion {
        path: path.into(),
        mode,
        source: Source::WorkDir,
    })
}

fn change(old: Option<FileVersion>, new: Option<FileVersion>) -> FileChange {
    FileChange {
        old,
        new,
        is_copy: false,
    }
}

#[test]
fn the_kind_follows_from_both_versions() {
    use FileMode::{Executable, Regular, Symlink};
    let kind = |old, new| change(old, new).kind();
    let file = || version("a", Regular);
    assert_eq!(kind(None, file()), ChangeKind::Added);
    assert_eq!(kind(file(), None), ChangeKind::Deleted);
    assert_eq!(kind(file(), file()), ChangeKind::Modified);
    assert_eq!(kind(file(), version("a", Executable)), ChangeKind::Modified);
    assert_eq!(kind(file(), version("b", Executable)), ChangeKind::Renamed);
    assert_eq!(kind(file(), version("a", Symlink)), ChangeKind::TypeChanged);
    assert_eq!(
        kind(version("a", Symlink), version("b", Symlink)),
        ChangeKind::Renamed,
    );
}

#[test]
fn a_change_is_known_by_its_new_path() {
    let renamed = change(
        version("old", FileMode::Regular),
        version("new", FileMode::Regular),
    );
    assert_eq!(renamed.path(), Some(&"new".into()));
    assert_eq!(renamed.renamed_from(), Some(&"old".into()));
    let deleted = change(version("old", FileMode::Regular), None);
    assert_eq!(deleted.path(), Some(&"old".into()));
    assert_eq!(deleted.renamed_from(), None);
    let same = change(
        version("old", FileMode::Regular),
        version("old", FileMode::Regular),
    );
    assert_eq!(same.renamed_from(), None);
}

#[test]
fn a_mode_change_needs_two_modes() {
    let (file, script) = (FileMode::Regular, FileMode::Executable);
    let changed = change(version("a", file), version("a", script));
    assert_eq!(changed.mode_change(), Some((file, script)));
    assert_eq!(
        change(version("a", file), version("a", file)).mode_change(),
        None,
    );
    assert_eq!(change(None, version("a", file)).mode_change(), None);
}

#[test]
fn a_mode_is_written_as_git_does() {
    use FileMode::{Executable, Regular, Submodule, Symlink};
    let written = [Regular, Executable, Symlink, Submodule].map(FileMode::octal);
    assert_eq!(written, ["100644", "100755", "120000", "160000"]);
}
