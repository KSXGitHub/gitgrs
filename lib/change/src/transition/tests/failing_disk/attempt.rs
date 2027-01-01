//! Letting the steps of an operation fail one after another, and checking what is left.

use super::PRECIOUS;
use crate::{
    ChangeError,
    testing::{Broken, Faults, copy, files},
};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;

type Entries = BTreeMap<String, String>;

/// What is at each path, without directories and without what this program leaves under a
/// name of its own.
fn entries(files: &str) -> Entries {
    files
        .lines()
        .filter_map(|line| line.split_once(": "))
        .filter(|(path, entry)| *entry != "directory" && !path.contains(".gitgrs-"))
        .map(|(path, entry)| (path.to_owned(), entry.to_owned()))
        .collect()
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Snapshot {
    /// Everything that git keeps but the objects.
    git: String,
    files: String,
}

impl Snapshot {
    pub(super) fn of(fixture: &Fixture) -> Self {
        let git = files(&fixture.join(".git"));
        let is_state = |line: &&str| !line.starts_with("objects");
        Self {
            git: git.split_inclusive('\n').filter(is_state).collect(),
            files: files(fixture.path()),
        }
    }

    /// The error names every file that is not as it was before, and where its content is if
    /// that is in no commit. What git keeps is as it was.
    fn assert_accounts_for(&self, fixture: &Fixture, error: &ChangeError) {
        let now = Self::of(fixture);
        assert_eq!(now.git, self.git, "{error}");
        let unrestored = match error {
            ChangeError::Unrestored { unrestored, .. } => &unrestored[..],
            _ => &[],
        };
        let (old, new) = (entries(&self.files), entries(&now.files));
        let paths = old.keys().chain(new.keys());
        for path in paths.filter(|path| old.get(*path) != new.get(*path)) {
            let absolute = fixture.join(path);
            let failure = unrestored.iter().find(|failure| failure.path == absolute);
            let Some(failure) = failure else {
                panic!("{path} is not as it was: {error}");
            };
            let Some(content) = old.get(path).filter(|entry| entry.contains(PRECIOUS)) else {
                continue;
            };
            let Some(kept_as) = &failure.kept_as else {
                panic!("nothing says where {path} is: {error}");
            };
            let kept_as = kept_as.strip_prefix(fixture.path()).unwrap().display();
            let kept = format!("{kept_as}: {content}\n");
            assert!(now.files.contains(&kept), "{path} is lost: {error}");
        }
    }
}

/// What an operation that succeeds is to bring about.
fn result(fixture: &Fixture) -> (String, Entries) {
    let commands: [&[&str]; 3] = [
        &["rev-parse", "--symbolic-full-name", "HEAD"],
        &["ls-files", "--stage"],
        &["diff", "--name-status", "HEAD"],
    ];
    let output = commands.map(|arguments| fixture.git_in(fixture.path(), arguments));
    (output.join("\n"), entries(&files(fixture.path())))
}

pub(super) type Operation = fn(&Fixture) -> Result<(), ChangeError>;

/// An operation on a disk whose failures can be planned.
pub(super) struct Attempt {
    pub(super) template: Fixture,
    pub(super) faults: &'static Faults,
    pub(super) operation: Operation,
}

impl Attempt {
    fn run(&self, broken: Broken) -> (Fixture, Result<(), ChangeError>) {
        let fixture = Fixture::empty_directory();
        copy(&self.template, &fixture);
        self.faults.plan(broken);
        let outcome = (self.operation)(&fixture);
        (fixture, outcome)
    }

    /// Let each step fail, alone and together with all later ones. After the last step whose
    /// failure ends the operation, let each step of taking it back fail as well. A failure
    /// that does not end the operation must not change its result.
    pub(super) fn assert_undone_or_accounted_for(&self) {
        let (fixture, outcome) = self.run(Broken::Nothing);
        outcome.unwrap();
        let steps = self.faults.attempts();
        let expected = result(&fixture);
        let before = Snapshot::of(&self.template);
        let mut last_failure = None;
        for step in 0..steps {
            let (fixture, outcome) = self.run(Broken::One(step));
            if let Err(error) = outcome {
                assert_eq!(Snapshot::of(&fixture), before, "{step}: {error}");
                last_failure = Some((step, self.faults.attempts()));
            } else {
                assert_eq!(result(&fixture), expected, "{step}");
            }
            let (fixture, outcome) = self.run(Broken::AllFrom(step));
            match outcome {
                Ok(()) => assert_eq!(result(&fixture), expected, "{step}"),
                Err(error) => before.assert_accounts_for(&fixture, &error),
            }
        }
        let (step, attempts) = last_failure.expect("an operation that can fail");
        for later in (step..attempts).skip(1) {
            let (fixture, outcome) = self.run(Broken::Two(step, later));
            before.assert_accounts_for(&fixture, &outcome.unwrap_err());
        }
    }
}
