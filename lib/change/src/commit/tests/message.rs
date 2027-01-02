use super::{request, resolved, run, show};
use crate::{
    ChangeError, CommitRequest, HookOutcome, initial_message,
    testing::{copy, new_fixture, open, revision},
};
use bstr::ByteSlice;
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

fn text(fixture: &Fixture, amend: bool) -> String {
    let amended = amend.then(|| revision(fixture, "HEAD"));
    let initial = initial_message(&open(fixture), amended, &Cancel::default()).unwrap();
    assert!(!matches!(initial.hook, HookOutcome::Failed(_)));
    initial.text
}

/// What git calls the hook with when it opens an editor.
fn arguments_from_git(fixture: &Fixture, arguments: &[&str]) -> String {
    let reference = Fixture::empty_directory();
    copy(fixture, &reference);
    reference.try_git_in(reference.path(), arguments);
    String::from_utf8(reference.read("seen")).unwrap()
}

#[test]
fn a_plain_commit_starts_with_nothing() {
    assert_eq!(text(&new_fixture(), false), "");
}

#[test]
fn the_template_is_proposed_wherever_it_is() {
    let fixture = new_fixture();
    fixture.write("doc/template", "\n\nsubject\n\nbody\n\n");
    fixture.git(["config", "commit.template", "doc/template"]);
    assert_eq!(text(&fixture, false), "subject\n\nbody\n");
}

/// git refuses to commit then, where this leaves the decision to the user.
#[test]
fn a_template_that_cannot_be_read_is_named_beside_an_empty_proposal() {
    let fixture = new_fixture();
    fixture.commit("first");
    let failure = |amended| {
        let initial = initial_message(&open(&fixture), amended, &Cancel::default()).unwrap();
        let text = initial.text;
        (
            text,
            initial.template_failure.map(|failure| failure.to_string()),
        )
    };
    for name in ["doc/missing", ".git", "~nobody-has-this-name/template"] {
        fixture.git(["config", "commit.template", name]);
        let refusal = fixture.try_git_in(fixture.path(), ["commit", "--allow-empty"]);
        assert!(!refusal.status.success(), "{name}");
        let (text, reason) = failure(None);
        assert_eq!(text, "", "{name}");
        let reason = reason.expect("it is no template");
        assert!(reason.contains(name), "{reason}");
    }
    let amended = Some(revision(&fixture, "HEAD"));
    assert_eq!(failure(amended), ("first\n".to_owned(), None));
}

#[test]
fn the_comments_of_a_template_and_a_hook_are_not_committed() {
    for comment in ["#", "%"] {
        let fixture = new_fixture();
        let template = format!("\n{comment} Why?\n\nTicket: \n{comment} Which?\n");
        fixture.write("template", &template);
        fixture.git(["config", "commit.template", "template"]);
        fixture.git(["config", "core.commentChar", comment]);
        let script = r#"cp "$1" seen; { printf '%s\n' '% one' '# two' three; cat seen; } > "$1""#;
        fixture.hook("prepare-commit-msg", script);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        reference.git(["commit", "--quiet", "--allow-empty"]);
        let proposal = text(&fixture, false);
        assert_eq!(fixture.read("seen").as_bstr(), template);
        let request = CommitRequest {
            allow_empty: true,
            ..request(&proposal)
        };
        run(&fixture, &request).unwrap();
        assert_eq!(show(&fixture, "%B|"), show(&reference, "%B|"));
    }
}

#[test]
fn the_configuration_decides_about_the_comments_of_a_template() {
    let cut = "# ------------------------ >8 ------------------------";
    for mode in ["whitespace", "verbatim", "scissors"] {
        let fixture = new_fixture();
        fixture.write("template", format!("# Summary\n\n# Why\n{cut}\nafter\n"));
        fixture.git(["config", "commit.template", "template"]);
        fixture.git(["config", "commit.cleanup", mode]);
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let proposal = text(&fixture, false);
        // Git cuts only a message that is edited, and adds comments to the others when they are.
        let edit = if mode == "scissors" {
            "--edit"
        } else {
            "--no-edit"
        };
        reference.git(["config", "core.editor", "true"]);
        reference.git([
            "commit",
            "--quiet",
            "--allow-empty",
            "--file=template",
            edit,
        ]);
        assert_eq!(
            proposal.trim_end(),
            show(&reference, "%B").trim_end(),
            "{mode}",
        );
    }
}

#[test]
fn amending_keeps_what_looks_like_a_comment_in_the_old_message() {
    let fixture = new_fixture();
    fixture.commit("first\n\n#4 is fixed");
    fixture.hook("prepare-commit-msg", r#"echo '# guidance' >> "$1""#);
    assert_eq!(text(&fixture, true), "first\n\n#4 is fixed\n");
}

#[test]
fn a_merge_proposes_its_message_without_the_list_of_conflicts() {
    let fixture = resolved(&["merge", "other"]);
    assert!(
        fixture
            .read(".git/MERGE_MSG")
            .ends_with(b"# Conflicts:\n#\tfile\n"),
    );
    assert_eq!(text(&fixture, false), "Merge branch 'other'\n");
    fixture.git(["config", "core.commentChar", "%"]);
    fixture.write(".git/MERGE_MSG", "one\n% two\n# three\n");
    assert_eq!(text(&fixture, false), "one\n# three\n");
    for mark in ["auto", ""] {
        fixture.git(["config", "core.commentChar", mark]);
        assert_eq!(text(&fixture, false), "one\n% two\n");
    }
}

#[test]
fn a_cherry_pick_and_a_squash_propose_theirs() {
    assert_eq!(
        text(&resolved(&["cherry-pick", "other"]), false),
        "picked\n",
    );
    let fixture = resolved(&["merge", "--squash", "other"]);
    let squash = text(&fixture, false);
    assert!(
        squash.starts_with("Squashed commit of the following:\n\ncommit "),
        "{squash}",
    );
    assert!(fixture.join(".git/SQUASH_MSG").exists());
}

#[test]
fn amending_proposes_the_whole_old_message() {
    let fixture = new_fixture();
    fixture.git(["config", "i18n.commitEncoding", "ISO-8859-1"]);
    fixture.commit("sujet\nencore\n\ncorps");
    fixture.write("message", b"caf\xe9\n");
    fixture.git([
        "commit",
        "--quiet",
        "--amend",
        "--allow-empty",
        "--file=message",
    ]);
    assert_eq!(text(&fixture, true), "café\n");
}

#[test]
fn the_hook_gets_the_source_as_from_git() {
    let plain = new_fixture();
    plain.commit("first");
    plain.write("template", "text");
    let templated = new_fixture();
    copy(&plain, &Fixture::empty_directory());
    templated.commit("first");
    templated.write("template", "text");
    templated.git(["config", "commit.template", "template"]);
    let squashed = resolved(&["merge", "--squash", "other"]);
    let squashed_cleanly = new_fixture();
    squashed_cleanly.commit_file("file", "1", "first");
    squashed_cleanly.git(["switch", "--quiet", "--create", "other"]);
    squashed_cleanly.commit_file("more", "1", "second");
    squashed_cleanly.git(["switch", "--quiet", "main"]);
    squashed_cleanly.git(["merge", "--quiet", "--squash", "other"]);
    for fixture in [
        &plain,
        &templated,
        &squashed,
        &squashed_cleanly,
        &resolved(&["merge", "other"]),
    ] {
        fixture.hook("prepare-commit-msg", r#"shift; echo "$# $*" > seen"#);
        let expected = arguments_from_git(fixture, &["commit", "--allow-empty"]);
        text(fixture, false);
        assert_eq!(String::from_utf8(fixture.read("seen")).unwrap(), expected);
    }
    let head = plain.git(["rev-parse", "HEAD"]);
    text(&plain, true);
    assert_eq!(
        String::from_utf8(plain.read("seen")).unwrap(),
        format!("2 commit {head}\n"),
    );
}

#[test]
fn the_hook_changes_the_proposal() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.hook("prepare-commit-msg", r#"echo "ticket $(cat "$1")" > "$1""#);
    assert_eq!(text(&fixture, true), "ticket first\n");
}

#[test]
fn a_hook_that_fails_leaves_the_proposal() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.hook("prepare-commit-msg", r#"echo > "$1"; exit 1"#);
    let amended = Some(revision(&fixture, "HEAD"));
    let initial = initial_message(&open(&fixture), amended, &Cancel::default()).unwrap();
    assert_eq!(initial.text, "first\n");
    assert!(matches!(initial.hook, HookOutcome::Failed(_)));
}

#[test]
fn a_prepared_message_that_cannot_be_read_is_not_passed_over() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.write(".git/MERGE_MSG/file", "");
    let outcome = initial_message(&open(&fixture), None, &Cancel::default());
    assert!(matches!(outcome, Err(ChangeError::File { .. })));
}
