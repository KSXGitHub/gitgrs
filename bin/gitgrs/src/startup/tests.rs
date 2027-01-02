use super::{Place, Startup, prepare};
use crate::arguments::Arguments;
use clap::Parser;
use gitgrs_fixture::Fixture;
use gitgrs_settings::Activity;
use gitgrs_ui::StartSelection;
use pretty_assertions::assert_eq;
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

fn start_in(directory: &Path, arguments: &[&OsStr]) -> Startup {
    let program = [OsStr::new("gitgrs")];
    let arguments = Arguments::parse_from(program.iter().chain(arguments));
    let place = Place {
        directory,
        git_dir: None,
        has_terminal: true,
    };
    prepare(&arguments, &place)
}

/// The repositories of the windows, and nothing for a window with the list of projects.
fn shown(startup: &Startup) -> Vec<Option<&Path>> {
    let windows = startup.windows.iter();
    windows.map(|window| window.repository.as_deref()).collect()
}

#[test]
fn every_repository_gets_one_window() {
    let [first, second] = [Fixture::new(), Fixture::new()];
    fs::create_dir(first.join("inner")).unwrap();
    let nowhere = first.path().with_added_extension("gone");
    let uri = format!("file://{}", second.path().display());
    let startup = start_in(
        Path::new("/"),
        &[
            first.join("inner").as_ref(),
            uri.as_ref(),
            nowhere.as_ref(),
            first.join(".git").as_ref(),
            "--commit".as_ref(),
            "--tags".as_ref(),
        ],
    );
    assert_eq!(shown(&startup), [Some(first.path()), Some(second.path())]);
    for window in &startup.windows {
        assert_eq!(window.activity, Some(Activity::Commit));
        assert_eq!(window.selection, StartSelection::Tags);
    }
    let [failure] = &startup.failures[..] else {
        panic!("{startup:?}");
    };
    assert_eq!(failure.path, nowhere);
    let message = failure.to_string();
    assert!(message.starts_with(nowhere.to_str().unwrap()), "{message}");
}

#[test]
fn a_failure_gets_a_window_of_its_own_only_without_a_terminal() {
    let [directory, working] = [Fixture::empty_directory(), Fixture::new()];
    let gone = directory.join("gone");
    let file = directory.join("file");
    directory.write("file", "");
    for (arguments, named) in [
        (vec![gone.as_path(), Path::new("--commit")], None),
        (
            vec![Path::new("--init"), &file, Path::new("--commit")],
            None,
        ),
        (
            vec![&gone, working.path(), Path::new("--commit")],
            Some(working.path()),
        ),
    ] {
        for has_terminal in [true, false] {
            let program = [Path::new("gitgrs")];
            let place = Place {
                directory: Path::new("/"),
                git_dir: None,
                has_terminal,
            };
            let arguments = Arguments::parse_from(program.iter().chain(&arguments));
            let startup = prepare(&arguments, &place);
            let expected = (named.is_some() || !has_terminal).then_some(named);
            assert_eq!(shown(&startup), Vec::from_iter(expected));
            assert_eq!(startup.failures.len(), 1);
            let mut windows = startup.windows.iter();
            assert!(windows.all(|window| window.activity == Some(Activity::Commit)));
        }
    }
}

#[test]
fn the_first_window_names_every_repository_that_could_not_be_opened() {
    let directory = Fixture::empty_directory();
    let [one, two] = ["one", "two"].map(|name| directory.join(name));
    let problem = |paths: &[&OsStr]| start_in(Path::new("/"), paths).problem();
    assert_eq!(problem(&[]), None);
    let first = problem(&[one.as_ref()]).unwrap();
    assert_eq!(first.title, "A repository could not be opened");
    assert!(
        first.text.starts_with(&format!("{}: ", one.display())),
        "{}",
        first.text,
    );
    let both = problem(&[one.as_ref(), two.as_ref()]).unwrap();
    assert_eq!(both.title, "Some repositories could not be opened");
    let lines: Vec<_> = both.text.lines().collect();
    assert_eq!(lines[0], first.text);
    assert!(
        lines[1].starts_with(&format!("{}: ", two.display())),
        "{lines:?}",
    );
}

/// The same place, as a path that leads upwards from where the tests run.
fn relative(path: &Path) -> PathBuf {
    let here = env::current_dir().unwrap();
    let upwards = here.components().skip(1).map(|_| "..");
    upwards
        .chain(path.strip_prefix("/").ok().and_then(Path::to_str))
        .collect()
}

/// “.” would not say which directory is meant.
#[test]
fn a_failure_names_the_whole_path() {
    let fixture = Fixture::new();
    fixture.git(["config", "core.repositoryFormatVersion", "1"]);
    fixture.git(["config", "extensions.somethingNew", "true"]);
    let here = env::current_dir().unwrap();
    for (named, expected) in [
        (relative(fixture.path()), fixture.path().to_owned()),
        (
            "no/repository/./here".into(),
            here.join("no/repository/here"),
        ),
        ("../nowhere".into(), here.join("../nowhere")),
    ] {
        let startup = start_in(Path::new("/"), &[named.as_ref()]);
        let text = startup.problem().unwrap().text;
        let expected = format!("{}: ", expected.display());
        assert!(text.starts_with(&expected), "{text}");
    }
    let place = Place {
        directory: &relative(fixture.path()),
        git_dir: None,
        has_terminal: true,
    };
    let startup = prepare(&Arguments::parse_from(["gitgrs"]), &place);
    assert_eq!(startup.failures[0].path, fixture.path());
}

#[test]
fn without_an_argument_the_current_directory_counts() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.join("inner")).unwrap();
    let startup = start_in(&fixture.join("inner"), &["--branches".as_ref()]);
    assert_eq!(shown(&startup), [Some(fixture.path())]);
    assert_eq!(startup.windows[0].selection, StartSelection::Branches);
    let startup = start_in(fixture.path(), &["--no-wd".as_ref()]);
    assert_eq!(shown(&startup), [None]);
}

#[test]
fn a_directory_without_a_repository_leads_to_the_list_of_projects() {
    let fixture = Fixture::empty_directory();
    let startup = start_in(fixture.path(), &["--commit".as_ref()]);
    assert_eq!(shown(&startup), [None]);
    assert_eq!(startup.windows[0].activity, Some(Activity::Commit));
    assert!(startup.failures.is_empty());
}

#[test]
fn a_repository_that_is_not_supported_is_no_place_for_another_one() {
    let fixture = Fixture::new();
    fixture.git(["config", "core.repositoryFormatVersion", "1"]);
    fixture.git(["config", "extensions.refStorage", "files"]);
    let config = String::from_utf8(fixture.read(".git/config")).unwrap();
    fixture.write(".git/config", format!("{config}\tsomethingNew = true\n"));
    fs::create_dir(fixture.join("inner")).unwrap();
    let inner = fixture.join("inner");
    for (arguments, windows) in [
        (&[][..], vec![None]),
        (&[OsStr::new("--init")], vec![]),
        (&[OsStr::new("--init"), inner.as_ref()], vec![]),
    ] {
        let startup = start_in(&inner, arguments);
        assert_eq!(shown(&startup), windows);
        let problem = startup.problem().expect("a reason").text;
        assert!(problem.contains("the extension somethingnew"), "{problem}");
        assert!(!inner.join(".git").exists());
    }
}

#[test]
fn the_variable_stands_for_an_argument() {
    let [named, other] = [Fixture::new(), Fixture::new()];
    let place = Place {
        directory: Path::new("/"),
        git_dir: Some(named.join(".git").into()),
        has_terminal: true,
    };
    let none = Arguments::parse_from(["gitgrs"]);
    assert_eq!(shown(&prepare(&none, &place)), [Some(named.path())]);
    let one = Arguments::parse_from(["gitgrs".as_ref(), other.path().as_os_str()]);
    assert_eq!(shown(&prepare(&one, &place)), [Some(other.path())]);
}

#[test]
fn a_repository_is_created_where_there_is_none() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.join("inner")).unwrap();
    let outside = Fixture::empty_directory();
    let new = outside.join("a/b");
    let init = OsStr::new("--init");
    let startup = start_in(
        Path::new("/"),
        &[init, fixture.join("inner").as_ref(), new.as_ref()],
    );
    assert_eq!(shown(&startup), [Some(fixture.path()), Some(&new)]);
    assert_eq!(startup.created, [&*new]);
    assert!(new.join(".git/HEAD").exists());
    let startup = start_in(&new, &[init]);
    assert_eq!(shown(&startup), [Some(&*new)]);
    assert!(startup.created.is_empty());
}

#[test]
fn a_repository_cannot_take_the_place_of_a_file() {
    let fixture = Fixture::empty_directory();
    fixture.write("file", "kept");
    let path = fixture.join("file");
    let startup = start_in(Path::new("/"), &["--init".as_ref(), path.as_ref()]);
    assert_eq!(shown(&startup), [None; 0]);
    assert_eq!(startup.failures.len(), 1);
    assert_eq!(fixture.read("file"), b"kept");
}

/// Two directories with files, of which the first is in a repository, and a bare repository.
fn outer_and_bare() -> (Fixture, Fixture) {
    let outer = Fixture::new();
    outer.write("files/file", "");
    let bare = Fixture::empty_directory();
    bare.git(["init", "--quiet", "--bare"]);
    (outer, bare)
}

/// The files lead to the repository around them, which is not the one that was named.
#[test]
fn a_repository_whose_files_are_in_another_one_is_handed_on_itself() {
    let (outer, bare) = outer_and_bare();
    let files = outer.join("files");
    bare.git(["config", "core.bare", "false"]);
    bare.git(["config", "core.worktree", files.to_str().unwrap()]);
    let named = start_in(Path::new("/"), &[bare.path().as_ref()]);
    assert_eq!(shown(&named), [Some(bare.path())]);
    let none = Arguments::parse_from(["gitgrs"]);
    let place = Place {
        directory: &files,
        git_dir: Some(bare.path().into()),
        has_terminal: true,
    };
    assert_eq!(shown(&prepare(&none, &place)), [Some(bare.path())]);
}

#[test]
fn another_working_directory_is_for_the_repository_that_is_not_named() {
    let (outer, bare) = outer_and_bare();
    let files = outer.join("files");
    let option = OsStr::new("--work-tree").to_owned();
    let program = [OsStr::new("gitgrs"), &option, files.as_ref()];
    let start = |named: &[&OsStr], git_dir: Option<&Path>| {
        let arguments = Arguments::parse_from(program.iter().chain(named));
        let place = Place {
            directory: outer.path(),
            git_dir: git_dir.map(Into::into),
            has_terminal: true,
        };
        let startup = prepare(&arguments, &place);
        assert!(startup.failures.is_empty(), "{startup:?}");
        let [window] = startup.windows.try_into().unwrap();
        (window.repository.unwrap(), window.work_tree)
    };
    let chosen = Some(files.clone());
    let bare = bare.path();
    assert_eq!(start(&[], Some(bare)), (bare.to_owned(), chosen.clone()));
    assert_eq!(start(&[], None), (outer.path().to_owned(), chosen));
    assert_eq!(start(&[bare.as_ref()], None), (bare.to_owned(), None));
}
