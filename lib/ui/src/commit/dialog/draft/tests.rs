use crate::commit::{dialog::tests::dialog_in, tests::opened};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;

/// A staged file, and a program that refuses to sign.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("old", "1\n", "Begin");
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    fixture.hook("sign", "exit 1");
    let program = fixture.join(".git/hooks/sign").display().to_string();
    fixture.git(["config", "gpg.format", "openpgp"]);
    fixture.git(["config", "gpg.program", &program]);
    fixture
}

#[test]
fn the_dialog_shows_the_author_of_the_configuration() {
    let fixture = fixture();
    fixture.git(["config", "author.name", "Ada"]);
    fixture.git(["config", "author.email", "ada@example.com"]);
    let stage = dialog_in(opened(&fixture));
    let texts = stage.texts();
    assert!(texts.contains(&"Ada <ada@example.com>"), "{texts:#?}");
}

#[test]
fn a_commit_is_signed_if_the_configuration_says_so() {
    for signs in [true, false] {
        let fixture = fixture();
        fixture.git(["config", "commit.gpgSign", &signs.to_string()]);
        let mut stage = dialog_in(opened(&fixture));
        stage.write("Done");
        stage.key(Modifiers::COMMAND, Key::Enter);
        if signs {
            stage.wait_for("The commit could not be signed");
        }
        let expected = if signs { "Begin" } else { "Done" };
        stage.wait_until("the commit", |_| {
            fixture.git(["log", "-1", "--format=%s"]) == expected
        });
    }
}

#[test]
fn a_template_that_cannot_be_read_is_named_and_the_user_can_go_on() {
    let fixture = fixture();
    fixture.git(["config", "commit.gpgSign", "false"]);
    fixture.git(["config", "commit.template", "no/template"]);
    fixture.hook("prepare-commit-msg", "echo 'no ticket'; exit 1");
    let mut stage = dialog_in(opened(&fixture));
    assert!(stage.shows("The template could not be read"));
    assert!(stage.shows("no/template"));
    assert!(stage.shows("no ticket"));
    stage.write("Done");
    stage.key(Modifiers::COMMAND, Key::Enter);
    stage.wait_until("the commit", |_| {
        fixture.git(["log", "-1", "--format=%s"]) == "Done"
    });
}
