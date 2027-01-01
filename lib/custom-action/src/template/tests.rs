use super::{Template, UnbalancedQuotes};
use crate::{ActionError, Values};
use bstr::BStr;
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use pretty_assertions::assert_eq;
use std::{ffi::OsString, os::unix::ffi::OsStrExt};

fn of_ref(name: &str) -> Values {
    let name = RefName::new(name).expect("a valid name");
    Values::of_ref(&name, Some((BStr::new("origin"), BStr::new("topic"))))
}

fn fill(command: &str, values: &Values) -> Vec<String> {
    let template = Template::parse(command).expect("split the command");
    let words = template.fill(values).expect("fill the command");
    let text = |word: OsString| word.to_string_lossy().into_owned();
    words.into_iter().map(text).collect()
}

#[test]
fn a_command_is_split_like_in_a_shell() {
    let words = |command| fill(command, &Values::default());
    assert_eq!(words("  git  log\t-1 "), ["git", "log", "-1"]);
    assert_eq!(
        words(r#"a 'b "c' "d 'e" f\ g"#),
        ["a", r#"b "c"#, "d 'e", "f g"],
    );
    assert_eq!(words(r#"'' "" a''b"#), ["", "", "ab"]);
    assert_eq!(words(r#""\$x \n \"""#), [r#"$x \n ""#]);
    assert_eq!(words(""), [""; 0]);
    for command in ["a 'b", r#"a "b"#, r"a \", r#""a\"#] {
        assert_eq!(Template::parse(command), Err(UnbalancedQuotes), "{command}");
    }
}

#[test]
fn every_placeholder_has_a_value() {
    let values = of_ref("refs/remotes/origin/topic").with_input("my text");
    for (word, expected) in [
        ("$name", "refs/remotes/origin/topic"),
        ("${shortname}", "origin/topic"),
        ("$remote_name/$remote-branch", "origin/topic"),
        ("${remote-name}", "origin"),
        ("x$input", "xmy text"),
        ("$input_ref", "my text"),
        ("${input}_ref", "my text_ref"),
        ("$input-old", "my text-old"),
        ("$shortname-old", "origin/topic-old"),
        ("$name_old", "$name_old"),
        ("$HOME ", "$HOME"),
        ("${name##*/}", "${name##*/}"),
        ("$", "$"),
        ("a$question", "a"),
    ] {
        assert_eq!(fill(word, &values), [expected], "{word}");
    }
}

#[test]
fn a_value_stays_in_its_word() {
    let values = of_ref(r#"refs/heads/a;touch'$(b)""#).with_input("one two");
    assert_eq!(
        fill("git $shortname '$input' end", &values),
        ["git", r#"a;touch'$(b)""#, "one two", "end"],
    );
}

#[test]
fn a_question_leaves_no_word_behind() {
    assert_eq!(
        fill("$question a '' $question", &Values::default()),
        ["a", ""],
    );
}

#[test]
fn a_foreign_value_is_no_option() {
    let name = RefName::new("refs/remotes/origin/-evil").expect("a valid name");
    let values = Values::of_ref(&name, Some((BStr::new("origin"), BStr::new("-evil"))));
    let values = values.with_input("--mine");
    let fill = |command| Template::parse(command).unwrap().fill(&values);
    for command in [
        "git push --delete $remote_branch",
        "sh -c 'git push --delete $remote_branch'",
    ] {
        let refused = fill(command);
        assert!(
            matches!(&refused, Err(ActionError::TakenForOption(value)) if value == "-evil"),
            "{refused:?}",
        );
    }
    assert!(fill("git push --delete=$remote_branch $input").is_ok());
}

#[test]
fn a_foreign_value_is_no_part_of_a_script() {
    for (name, is_harmless) in [
        ("fix/#123", true),
        ("café-1.0_a+b@c=d,e%", true),
        ("#123", false),
        ("a;b", false),
        ("a$b", false),
        ("a`b", false),
        ("a'b", false),
        ("a(b", false),
        ("a|b", false),
    ] {
        let values = of_ref(&format!("refs/heads/{name}"));
        for command in ["sh -c 'echo $shortname'", "echo $shortname"] {
            let filled = Template::parse(command).unwrap().fill(&values);
            assert_eq!(filled.is_ok(), is_harmless, "{command} with {name}");
        }
    }
}

#[test]
fn a_value_keeps_its_bytes() {
    let name = RefName::new(&b"refs/heads/caf\xe9"[..]).expect("a valid name");
    let template = Template::parse("$shortname").unwrap();
    let words = template.fill(&Values::of_ref(&name, None)).unwrap();
    assert_eq!(words[0].as_bytes(), b"caf\xe9");
}

#[test]
fn a_command_says_what_it_needs() {
    let needs = |command| {
        let template = Template::parse(command).unwrap();
        (template.needs_input(), template.needs_consent())
    };
    assert_eq!(needs("a $name"), (false, false));
    assert_eq!(needs("a $input_ref $question"), (true, true));
    assert_eq!(needs("sh -c 'a $input $question'"), (true, true));
}

#[test]
fn a_commit_is_named_by_its_id() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1\n", "Begin");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let commit = repository.resolve("HEAD".into()).expect("find the commit");
    let id = fixture.git(["rev-parse", "HEAD"]);
    assert_eq!(fill("$sha", &Values::of_commit(commit)), [id.trim()]);
}
