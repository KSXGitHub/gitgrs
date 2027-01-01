use super::script_position;
use crate::{Template, Values};
use pretty_assertions::assert_eq;

fn position(command: &str) -> Option<usize> {
    let words: Vec<String> = command.split(' ').map(str::to_owned).collect();
    script_position(&words)
}

#[test]
fn a_script_is_what_a_shell_is_told_to_run() {
    for (command, expected) in [
        ("bash -c script", Some(2)),
        ("/bin/sh -ec script", Some(2)),
        ("env A=1 bash --norc -c script", Some(5)),
        ("bash -euo pipefail -c script", Some(4)),
        ("bash -c -e script name", Some(3)),
        ("bash --rcfile file", None),
        ("bash script.sh -c", None),
        ("git log -c", None),
        ("bash -c", None),
    ] {
        assert_eq!(position(command), expected, "{command}");
    }
}

/// The script as the shell gets it.
fn script(text: &str) -> String {
    let quoted = text.replace('\'', r"'\''");
    let template = Template::parse(&format!("sh -c '{quoted}'")).expect("split the command");
    let words = template.fill(&Values::default()).expect("fill the command");
    words[2].to_string_lossy().into_owned()
}

#[test]
fn placeholders_become_quoted_variables() {
    for (text, expected) in [
        ("git log $sha | less", r#"git log "$sha" | less"#),
        (r#"echo "a $name b""#, r#"echo "a ""$name"" b""#),
        ("echo 'a ${remote-name}'", r#"echo 'a '"$remote_name"''"#),
        (r#"echo \"$name"#, r#"echo \""$name""#),
        ("echo 'a' $name", r#"echo 'a' "$name""#),
        (r#"echo "a" $name"#, r#"echo "a" "$name""#),
        ("$question true $HOME", " true $HOME"),
        ("echo ${name##*/}", "echo ${name##*/}"),
    ] {
        assert_eq!(script(text), expected, "{text}");
    }
}
