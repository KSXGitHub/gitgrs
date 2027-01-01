use super::Request;
use crate::commit::files::{Item, ItemKind, Section};
use gitgrs_git::{FileChange, FileMode, FileVersion, Source};
use pretty_assertions::assert_eq;

fn version(mode: FileMode) -> Option<FileVersion> {
    Some(FileVersion {
        path: "path".into(),
        mode,
        source: Source::WorkDir,
    })
}

fn item(kind: ItemKind) -> Item {
    Item {
        path: "path".into(),
        kind,
    }
}

fn changed(mode: FileMode) -> Item {
    let change = FileChange {
        old: version(mode),
        new: version(mode),
        is_copy: false,
    };
    item(ItemKind::File(change.into()))
}

fn deleted() -> Item {
    let change = FileChange {
        old: version(FileMode::Regular),
        ..FileChange::default()
    };
    item(ItemKind::File(change.into()))
}

/// What it has is in another repository, and would not come back.
#[test]
fn a_submodule_is_not_discarded() {
    let (file, module) = (changed(FileMode::Regular), changed(FileMode::Submodule));
    let can_discard = |chosen: &[&Item]| Request::Discard.is_possible(Section::Unstaged, chosen);
    assert!(!can_discard(&[&module]));
    assert!(can_discard(&[&file]));
    assert!(can_discard(&[&module, &file]), "the file alone");
}

#[test]
fn nothing_but_untracked_files_is_deleted() {
    let file = changed(FileMode::Regular);
    let sections = Section::ALL.into_iter();
    let possible = sections.filter(|section| Request::Delete.is_possible(*section, &[&file]));
    assert_eq!(possible.collect::<Vec<_>>(), [Section::Untracked]);
    let nested = item(ItemKind::Nested);
    assert!(!Request::Delete.is_possible(Section::Untracked, &[&nested]));
}

#[test]
fn only_what_is_a_file_is_edited() {
    let can_edit = |chosen: &[&Item]| Request::Edit.is_possible(Section::Unstaged, chosen);
    let file = changed(FileMode::Regular);
    assert!(can_edit(&[&file]));
    for other in [
        deleted(),
        changed(FileMode::Submodule),
        item(ItemKind::Nested),
        item(ItemKind::DirtySubmodule),
    ] {
        assert!(!can_edit(&[&other]), "{other:?}");
        assert!(!can_edit(&[&file, &other]), "{other:?}");
    }
}
