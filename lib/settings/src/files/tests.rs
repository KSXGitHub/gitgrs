use super::Files;
use crate::directories::Directories;
use pretty_assertions::assert_eq;
use std::{
    fs,
    path::{Path, PathBuf},
};

const BOOKMARKS: &str = r#"<xbel>
  <bookmark href="file:///old" visited="2024-01-02T03:04:05Z"/>
  <bookmark href="file:///new" visited="2025-01-02T03:04:05Z"/>
</xbel>"#;

/// The projects of a user who has a file of Gitg with this content, and the errors.
fn load(home: &Path, bookmarks: &str) -> (Files, usize, Vec<PathBuf>) {
    let file = home.join("repositories.gbookmarks");
    fs::write(&file, bookmarks).expect("write the bookmarks");
    let (files, errors) = Files::load(&Directories {
        config: home.join("config"),
        data: home.join("data"),
        state: home.join("state"),
        bookmarks: Some(file),
    });
    let projects = files.projects.get().by_recency();
    let paths = projects.into_iter().map(|project| project.path.into());
    let paths = paths.collect();
    (files, errors.len(), paths)
}

#[test]
fn the_projects_of_gitg_are_copied_once() {
    let home = tempfile::tempdir().expect("make a directory");
    let (files, errors, paths) = load(home.path(), BOOKMARKS);
    assert_eq!((errors, paths), (0, vec!["/new".into(), "/old".into()]));
    files
        .projects
        .update(|projects| projects.remove(Path::new("/old")));
    files.save().expect("save the files");
    let (_, errors, paths) = load(home.path(), BOOKMARKS);
    assert_eq!((errors, paths), (0, vec![PathBuf::from("/new")]));
}

#[test]
fn a_broken_list_of_gitg_is_an_error() {
    let home = tempfile::tempdir().expect("make a directory");
    let (files, errors, paths) = load(home.path(), "<bookmark");
    assert_eq!((errors, paths), (1, Vec::new()));
    assert!(files.is_saved());
}

type Change = fn(&Files);

#[test]
fn a_change_of_any_file_is_unsaved_until_it_is_written() {
    let home = tempfile::tempdir().expect("make a directory");
    let (files, errors) = Files::in_directory(home.path());
    assert!(errors.is_empty(), "{errors:?}");
    let changes: [(&str, Change); 7] = [
        ("preferences", |files| files.preferences.update(|_| {})),
        ("projects", |files| files.projects.update(|_| {})),
        ("messages", |files| files.messages.update(|_| {})),
        ("inputs", |files| files.inputs.update(|_| {})),
        ("words", |files| files.words.update(|_| {})),
        ("window", |files| files.window.update(|_| {})),
        ("commit", |files| files.commit.update(|_| {})),
    ];
    for (name, change) in changes {
        assert!(files.is_saved(), "before the change of {name}");
        change(&files);
        assert!(!files.is_saved(), "{name}");
        files.save().expect("save the files");
        let file = home.path().join(name).with_extension("toml");
        assert!(file.exists(), "{name}");
    }
    assert!(files.is_saved());
}
