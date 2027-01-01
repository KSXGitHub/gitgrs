use super::{Program, first_word};
use crate::Environment;
use gitgrs_fixture::Fixture;
use gix::{config::Source, open::Options, sec::Trust};
use pretty_assertions::assert_eq;

#[test]
fn the_first_word_is_read_like_a_shell_reads_it() {
    for (line, word) in [
        ("ssh -i key", "ssh"),
        ("  ssh\t-v", "ssh"),
        ("ssh", "ssh"),
        ("", ""),
        ("'/a directory/ssh' -v", "/a directory/ssh"),
        (r#""/it's/ssh""#, "/it's/ssh"),
        (r"/a\ directory/ssh -v", "/a directory/ssh"),
        (r#""a \" quote""#, r#"a " quote"#),
        (r"'a \ backslash'", r"a \ backslash"),
    ] {
        assert_eq!(first_word(line), word, "{line}");
    }
}

fn with_setting(command: &str, trust: Trust) -> gix::Repository {
    let fixture = Fixture::new();
    fixture.git(["config", "core.sshCommand", command]);
    let options = Options::default().with_trust(trust);
    options.open(fixture.path()).expect("a repository")
}

fn configured(repository: &gix::Repository) -> Option<Program> {
    Program::configured(repository, &Environment::default())
}

/// Whoever owns the repository would decide what this user runs.
#[test]
fn a_repository_of_another_user_does_not_choose_the_program() {
    let chosen = Some(Program::Line("chosen".into()));
    assert_eq!(configured(&with_setting("chosen", Trust::Full)), chosen);
    assert_eq!(configured(&with_setting("chosen", Trust::Reduced)), None);
    assert_eq!(configured(&with_setting("", Trust::Full)), None);
}

/// The library reads `GIT_SSH_COMMAND` of this process into the configuration.
#[test]
fn a_variable_counts_only_if_the_session_has_it() {
    let mut repository = with_setting("chosen", Trust::Full);
    repository
        .config_snapshot_mut()
        .append_config(["core.sshCommand=variable"], Source::EnvOverride)
        .expect("a setting");
    let chosen = Some(Program::Line("chosen".into()));
    assert_eq!(configured(&repository), chosen);
}
