use super::{choose, opened, status};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

#[test]
fn a_question_names_ten_files_and_counts_the_others() {
    for (count, rest) in [
        (10, None),
        (11, Some("and one more")),
        (12, Some("and 2 more")),
    ] {
        let fixture = Fixture::new();
        fixture.commit_file("file", "1\n", "Begin");
        for number in 1..=count {
            fixture.write(format!("new {number:02}"), "1\n");
        }
        let mut stage = opened(&fixture);
        stage.click("new 01");
        stage.key(Modifiers::COMMAND, Key::A);
        choose(&mut stage, "new 01", "Delete files…");
        stage.wait_until("the question", |stage| {
            let mut texts = stage.texts().into_iter();
            texts.any(|text| text.starts_with("These files will be deleted."))
        });
        let question = stage.texts().join("\n");
        let (_, named) = question.split_once("This cannot be undone.").unwrap();
        assert!(named.contains("new 01") && named.contains("new 10"));
        assert!(!named.contains("new 11"), "{named}");
        assert_eq!(named.contains(" more"), rest.is_some(), "{named}");
        assert!(named.contains(rest.unwrap_or_default()), "{named}");
        stage.click("Delete");
        stage.wait_for("No untracked files");
        assert_eq!(status(&fixture), [""; 0]);
    }
}

/// It may hold work that is nowhere else.
#[test]
fn a_repository_inside_stays_when_everything_untracked_is_deleted() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    fixture.write("note", "1\n");
    fixture.git(["init", "--quiet", "nested"]);
    let mut stage = opened(&fixture);
    stage.click("note");
    stage.key(Modifiers::COMMAND, Key::A);
    choose(&mut stage, "note", "Delete files…");
    let is_question = |text: &&str| text.contains("This cannot be undone.");
    stage.wait_until("the question", |stage| {
        stage.texts().iter().any(is_question)
    });
    let question = stage.texts().into_iter().find(is_question).unwrap();
    assert!(question.ends_with("\n\nnote"), "{question}");
    stage.click("Delete");
    stage.wait_until("the end", |_| !fixture.join("note").exists());
    assert!(fixture.join("nested/.git").exists());
}
