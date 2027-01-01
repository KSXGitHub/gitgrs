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

/// Every command that is refused hands the name to a shell.
#[test]
fn a_name_is_never_run_as_a_command() {
    let fixture = Fixture::new();
    let name = RefName::new("refs/heads/a;touch${IFS}evil").unwrap();
    let values = Values::of_ref(&name, None);
    for command in [
        "echo $shortname",
        "sh -c 'echo $shortname'",
        r#"sh -c "echo '$shortname'""#,
        "bash --rcfile /dev/null -c 'echo $shortname'",
        "env -u bash bash -c 'echo $shortname'",
        r#"script -qec "echo $shortname" /dev/null"#,
        r#"sh -c 'sh -c "echo $shortname"'"#,
        r#"sh -c 'eval "echo $shortname"'"#,
        "git -c alias.x='!echo $shortname' x",
    ] {
        let refused = run_in(fixture.path(), command, &values);
        let reason = refused.expect_err(command).to_string();
        assert!(reason.contains(&name.short().to_string()), "{reason}");
        assert!(!fixture.join("evil").exists(), "{command}");
    }
    fixture.commit_file("file", "", "The only change");
    fixture.git(["branch", &name.short().to_string()]);
    let printed = output(&fixture, "git log --format=%s $shortname", &values);
    assert_eq!(printed, "The only change\n");
}

#[test]
fn what_the_user_enters_is_one_word_of_a_script() {
    let fixture = Fixture::new();
    let values = Values::default().with_input("it's; $(touch evil)");
    for command in [
        "sh -c 'echo $input'",
        r#"sh -c 'echo "$input"'"#,
        r#"sh -c "echo '$input'""#,
        "bash -euo pipefail -c 'echo ${input} | cat'",
    ] {
        let printed = output(&fixture, command, &values);
        assert_eq!(printed.trim_end(), "it's; $(touch evil)", "{command}");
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

#[test]
fn a_command_that_asks_on_the_terminal_says_so() {
    let fixture = Fixture::new();
    let outcome = run_in(fixture.path(), "sh -c 'kill -TTIN 0'", &Values::default());
    assert!(
        matches!(outcome, Err(ActionError::AskedOnTerminal)),
        "{outcome:?}",
    );
}
