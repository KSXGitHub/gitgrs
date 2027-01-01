//! Switching between random trees with random local changes, here and with git.

use super::{switch, without_clock};
use crate::{
    ChangeError,
    testing::{Dice, copy, new_fixture, state},
};
use command_extra::CommandExtra;
use gitgrs_fixture::{Fixture, isolation};
use pretty_assertions::assert_eq;
use std::{
    fmt::Write as _,
    fs,
    io::Write as _,
    os::unix::fs::symlink,
    process::{Command, Stdio},
};

/// Paths that are often in each other's way.
const PATHS: [&str; 9] = ["a", "a/b", "a/b/c", "a/d", "d", "d/e", "d/f/g", "f", "x/y"];
/// Contents of files, which are destinations of symbolic links as well.
const CONTENTS: [&str; 3] = ["a", "f", "x"];
const KINDS: [&str; 6] = ["100644", "100644", "100644", "100755", "120000", "160000"];
const BRANCHES: usize = 12;

/// Whether one of the paths would have to be both a file and a directory.
fn is_in_the_way(path: &str, other: &str) -> bool {
    let is_below = |path: &str, directory: &str| {
        path.strip_prefix(directory)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    is_below(path, other) || is_below(other, path)
}

/// A branch for each of some random trees.
fn random_trees(dice: &mut Dice) -> Fixture {
    let fixture = new_fixture();
    let mut stream = String::new();
    for number in 0..BRANCHES {
        writeln!(stream, "commit refs/heads/tree-{number}").unwrap();
        writeln!(stream, "committer C <c@example.com> 1700000000 +0000").unwrap();
        writeln!(stream, "data 0").unwrap();
        let mut taken: Vec<&str> = Vec::new();
        for _ in 0..PATHS.len() {
            let path = *dice.pick(&PATHS);
            if taken.iter().any(|other| is_in_the_way(path, other)) {
                continue;
            }
            taken.push(path);
            match *dice.pick(&KINDS) {
                "160000" => writeln!(stream, "M 160000 {} {path}", "1".repeat(40)),
                mode => {
                    let content = dice.pick(&CONTENTS);
                    let size = content.len();
                    writeln!(stream, "M {mode} inline {path}\ndata {size}\n{content}")
                }
            }
            .unwrap();
        }
    }
    let mut import = Command::new("git")
        .with_current_dir(fixture.path())
        .with_args(["fast-import", "--quiet"])
        .with_envs(isolation())
        .with_stdin(Stdio::piped())
        .spawn()
        .unwrap();
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(import.wait().unwrap().success());
    fixture
}

/// Change something in the working directory or the index, as far as the files
/// that are there allow it.
fn change_something(fixture: &Fixture, dice: &mut Dice) {
    let path = *dice.pick(&PATHS);
    let file = fixture.join(path);
    let content = *dice.pick(&CONTENTS);
    match dice.roll(8) {
        0..=2 => {
            fs::create_dir_all(file.parent().unwrap()).ok();
            fs::write(&file, content).ok();
        }
        3 => {
            fs::remove_file(&file).ok();
            fs::create_dir_all(file.parent().unwrap()).ok();
            symlink(content, &file).ok();
        }
        4 => {
            fs::remove_file(&file)
                .or_else(|_| fs::remove_dir_all(&file))
                .ok();
        }
        5 | 6 => {
            fixture.try_git_in(fixture.path(), ["add", "--force", "--all", path]);
        }
        _ => {
            let arguments = ["rm", "-r", "--quiet", "--cached", "--force", path];
            fixture.try_git_in(fixture.path(), arguments);
        }
    }
}

/// Either both refuse, or both succeed with the same result, or the crate alone
/// refuses. It does where a new file needs the place of a directory that holds a
/// local change, or the other way around: git deletes the change there, or leaves
/// the new file out. It does as well for a file that took the place of a submodule,
/// which git overwrites without a look.
#[test]
fn a_random_switch_ends_as_with_git() {
    for seed in 0..4 {
        let mut dice = Dice::new(seed);
        let fixture = random_trees(&mut dice);
        for _ in 0..10 {
            compare_one_switch(&fixture, &mut dice, seed);
        }
    }
}

/// Whether git loses a local change at `path`, as the test of random switches
/// describes.
fn git_would_overwrite(fixture: &Fixture, path: &str, to: &str) -> bool {
    let entry = fixture.git(["ls-files", "--stage", "--", path]);
    let target = fixture.git(["ls-tree", "-r", "--name-only", to]);
    let mut others = target.lines().filter(|new| *new != path);
    entry.starts_with("160000") || others.any(|new| is_in_the_way(new, path))
}

fn compare_one_switch(fixture: &Fixture, dice: &mut Dice, seed: u64) {
    let [from, to] = [(); 2].map(|()| format!("tree-{}", dice.roll(BRANCHES)));
    fixture.git(["checkout", "--quiet", "--force", &from]);
    fixture.git(["clean", "--quiet", "--force", "--force", "-d", "-x"]);
    fixture.write(".git/info/exclude", *dice.pick(&["d\n", ""]));
    for _ in 0..dice.roll(5) {
        change_something(fixture, dice);
    }
    let before = state(fixture, fixture.path());
    let reference = Fixture::empty_directory();
    copy(fixture, &reference);

    let theirs = reference.try_git_in(reference.path(), ["switch", "--quiet", &to]);
    let ours = switch(fixture, &to);

    let context = format!(
        "seed {seed}, {from} to {to}\n{before}\ngit: {}\nhere: {ours:?}",
        String::from_utf8_lossy(&theirs.stderr),
    );
    match &ours {
        Ok(()) => {
            assert!(theirs.status.success(), "git refuses: {context}");
            let ours = state(fixture, fixture.path());
            let theirs = state(&reference, reference.path());
            assert_eq!(without_clock(&ours), without_clock(&theirs), "{context}");
        }
        Err(ChangeError::Collisions(collisions)) => {
            assert_eq!(state(fixture, fixture.path()), before, "{context}");
            let mut paths = collisions
                .collisions
                .iter()
                .map(|collision| collision.path.to_string());
            let git_overwrites = paths.all(|path| git_would_overwrite(fixture, &path, &to));
            assert!(git_overwrites || !theirs.status.success(), "{context}");
        }
        Err(_) => panic!("{context}"),
    }
}
