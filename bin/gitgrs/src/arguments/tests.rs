use super::Arguments;
use bstr::BString;
use clap::{CommandFactory, Parser, error::ErrorKind};
use gitgrs_settings::Activity;
use gitgrs_ui::StartSelection;
use pretty_assertions::assert_eq;
use std::{ffi::OsString, os::unix::ffi::OsStringExt};

fn parse(arguments: &[&str]) -> Result<Arguments, clap::Error> {
    Arguments::try_parse_from([&["gitgrs"], arguments].concat())
}

#[test]
fn the_definition_holds_no_contradiction() {
    Arguments::command().debug_assert();
}

#[test]
fn the_activity_is_up_to_the_preferences_unless_it_is_named() {
    for (arguments, activity) in [
        (&[][..], None),
        (&["--activity", "history"], Some(Activity::History)),
        (&["--activity=commit"], Some(Activity::Commit)),
        (&["--commit"], Some(Activity::Commit)),
        (&["-c"], Some(Activity::Commit)),
    ] {
        assert_eq!(
            parse(arguments).unwrap().activity(),
            activity,
            "{arguments:?}",
        );
    }
    for (name, unknown) in [("dance", Some("dance")), ("", None), ("commit", None)] {
        let arguments = parse(&["--activity", name]).unwrap();
        assert_eq!(arguments.unknown_activity(), unknown);
    }
    let unknown = parse(&["--activity", "dance"]).unwrap();
    assert_eq!(unknown.activity(), None);
}

#[test]
fn one_part_of_the_history_is_chosen() {
    let named = || StartSelection::Ref(BString::from("topic"));
    for (arguments, selection) in [
        (&[][..], StartSelection::Preferred),
        (&["--all"], StartSelection::AllCommits),
        (&["-a"], StartSelection::AllCommits),
        (&["--branches"], StartSelection::Branches),
        (&["-b"], StartSelection::Branches),
        (&["--remotes"], StartSelection::Remotes),
        (&["-r"], StartSelection::Remotes),
        (&["--tags"], StartSelection::Tags),
        (&["-t"], StartSelection::Tags),
        (&["--select-reference", "topic"], named()),
        (&["-s", "topic"], named()),
    ] {
        assert_eq!(
            parse(arguments).unwrap().selection(),
            selection,
            "{arguments:?}",
        );
    }
    for (arguments, selection) in [
        (["-s", "topic", "-t"], StartSelection::Tags),
        (["-s", "topic", "-r"], StartSelection::Remotes),
        (["-t", "-r", "-b"], StartSelection::Branches),
        (["-t", "-b", "-a"], StartSelection::AllCommits),
    ] {
        let first = parse(&arguments).unwrap().selection();
        assert_eq!(first, selection, "{arguments:?}");
    }
}

#[test]
fn a_name_need_not_be_text() {
    let name = || OsString::from_vec(b"\xff".to_vec());
    let arguments = ["gitgrs".into(), "-s".into(), name(), name()];
    let arguments = Arguments::try_parse_from(arguments).unwrap();
    assert_eq!(arguments.repositories, [name()]);
    let selection = StartSelection::Ref(BString::from(b"\xff"));
    assert_eq!(arguments.selection(), selection);
}

#[test]
fn the_version_is_printed_for_either_letter() {
    for argument in ["--version", "-v", "-V"] {
        let answer = parse(&[argument]).unwrap_err();
        assert_eq!(answer.kind(), ErrorKind::DisplayVersion, "{argument}");
        let expected = concat!("gitgrs ", env!("CARGO_PKG_VERSION"), "\n");
        assert_eq!(answer.to_string(), expected);
    }
}
