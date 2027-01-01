use crate::{ActionError, Check, Finished, Template, Values};
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{fs, path::Path};

fn repository(directory: &Path) -> Repository {
    Repository::open(directory).expect("open the repository")
}

fn template(command: &str) -> Template {
    Template::parse(command).expect("split the command")
}

fn run_in(directory: &Path, command: &str, values: &Values) -> Result<Finished, ActionError> {
    template(command).run(&repository(directory), values, &Cancel::default())
}

fn output(fixture: &Fixture, command: &str, values: &Values) -> String {
    let finished = run_in(fixture.path(), command, values).expect("run the command");
    assert!(finished.is_success, "{finished:?}");
    finished.output
}

#[test]
fn a_command_runs_in_the_working_directory() {
    let fixture = Fixture::new();
    let here = fs::canonicalize(fixture.path()).unwrap();
    let printed = output(&fixture, "pwd -P", &Values::default());
    assert_eq!(printed.trim_end(), here.to_string_lossy());
    fixture.git(["init", "--quiet", "--bare", "bare.git"]);
    let bare = run_in(&fixture.join("bare.git"), "pwd -P", &Values::default());
    let bare = bare.expect("run the command");
    assert_eq!(
        bare.output.trim_end(),
        here.join("bare.git").to_string_lossy(),
    );
}

/// The shell would run what is in the name of the branch if it were a part of the script.
#[test]
fn no_value_is_a_command() {
    let fixture = Fixture::new();
    let name = RefName::new("refs/heads/a;touch${IFS}evil;`touch${IFS}evil`").unwrap();
    let values = Values::of_ref(&name, None);
    for command in [
        "echo $shortname",
        "sh -c 'echo $shortname'",
        r#"sh -c 'echo "$shortname"'"#,
        r#"sh -c "echo '$shortname'""#,
        "bash -euo pipefail -c 'echo ${shortname} | cat'",
    ] {
        let printed = output(&fixture, command, &values);
        assert_eq!(printed.trim_end(), name.short().to_string(), "{command}");
        assert!(!fixture.join("evil").exists(), "{command}");
    }
}

#[test]
fn a_check_is_a_value_or_a_command() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).unwrap();
    let run = |check: Check| check.run(&repository, &Values::default(), &Cancel::default());
    let command = |text| Check::Command(Template::parse(text).unwrap());
    assert!(run(Check::Known(true)).unwrap() && run(command("true")).unwrap());
    assert!(!run(Check::Known(false)).unwrap() && !run(command("false")).unwrap());
    assert!(matches!(
        run(command("/no/such/program")),
        Err(ActionError::Unstartable { .. }),
    ));
    assert!(matches!(run(command("")), Err(ActionError::Empty)));
}

#[test]
fn a_failure_tells_the_status_and_both_streams() {
    let fixture = Fixture::new();
    let command = "sh -c 'echo one; echo two >&2; exit 3'";
    let finished = run_in(fixture.path(), command, &Values::default()).unwrap();
    assert_eq!(
        finished,
        Finished {
            is_success: false,
            status: "exit status: 3".to_owned(),
            output: "one\ntwo\n".to_owned(),
        },
    );
}
