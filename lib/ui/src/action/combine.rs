use super::job::{Job, with_hook};
use crate::{dialog::Question, env::Env, operation::Outcome, repository::Opened};
use gitgrs_change::{
    Conflicts, Destination, FastForward, MergeOutcome, MergeSource, PickOutcome, checkout_conflicts,
};
use gitgrs_git::{BranchName, CommitId, RefName, Repository};
use std::sync::Arc;

/// How many conflicts are listed before the rest is only counted.
const LISTED: usize = 8;

pub(super) fn merge(opened: &Opened, source: RefName, into: BranchName, env: &mut Env<'_>) {
    let is_head = opened.snapshot.head.branch() == Some(&into);
    let name = source.short().to_string();
    let job = Job {
        title: format!("Merge “{name}” into “{into}”"),
        failure: "Failed to merge",
        repository: opened.repository.clone(),
        run: Arc::new(move |repository, cancel| {
            let source = MergeSource::Ref(source.clone());
            let destination = Destination::Branch(into.clone());
            let fast_forward = FastForward::Never;
            let outcome =
                gitgrs_change::merge(repository, &source, &destination, fast_forward, cancel)?;
            Ok(match outcome {
                MergeOutcome::AlreadyUpToDate => {
                    Outcome::done(format!("“{into}” already has all of “{name}”."))
                }
                MergeOutcome::FastForwarded(committed) | MergeOutcome::Merged(committed) => {
                    let message = format!("“{name}” is merged into “{into}”.");
                    Outcome::done(with_hook(message, committed.hook))
                }
                MergeOutcome::Conflicts(conflicts) => {
                    let missing = (!is_head).then(|| into.clone());
                    settle(
                        "Merge has conflicts",
                        repository.clone(),
                        conflicts,
                        missing,
                    )
                }
            })
        }),
    };
    job.start(env);
}

pub(super) fn cherry_pick(opened: &Opened, commit: CommitId, onto: BranchName, env: &mut Env<'_>) {
    let is_head = opened.snapshot.head.branch() == Some(&onto);
    let short: String = commit.to_string().chars().take(6).collect();
    let job = Job {
        title: format!("Cherry-pick “{short}” onto “{onto}”"),
        failure: "Failed to cherry-pick",
        repository: opened.repository.clone(),
        run: Arc::new(move |repository, cancel| {
            let destination = Destination::Branch(onto.clone());
            let outcome = gitgrs_change::cherry_pick(repository, commit, &destination, cancel)?;
            Ok(match outcome {
                PickOutcome::Empty => {
                    Outcome::done(format!("“{onto}” already has the change of {short}."))
                }
                PickOutcome::Committed(committed) => {
                    let message = format!("{short} is picked onto “{onto}”.");
                    Outcome::done(with_hook(message, committed.hook))
                }
                PickOutcome::Conflicts(conflicts) => {
                    let missing = (!is_head).then(|| onto.clone());
                    let title = "Cherry-pick has conflicts";
                    settle(title, repository.clone(), conflicts, missing)
                }
            })
        }),
    };
    job.start(env);
}

/// Ask whether to write conflicts to the working directory. `missing` is the branch that has
/// to be checked out for that.
fn settle(
    title: &'static str,
    repository: Repository,
    conflicts: Conflicts,
    missing: Option<BranchName>,
) -> Outcome {
    let mut text = String::from("These files have conflicts:\n");
    for conflict in conflicts.files.iter().take(LISTED) {
        text.push_str(&format!("\n  {}", conflict.path));
    }
    let rest = conflicts.files.len().saturating_sub(LISTED);
    if rest > 0 {
        text.push_str(&format!("\n  and {rest} more"));
    }
    text.push_str("\n\nDo you want to have them in the working directory, to resolve them there?");
    if let Some(branch) = missing {
        text.push_str(&format!(" “{branch}” will be checked out first."));
    }
    Outcome::then(move |env| {
        Question::new(title, text)
            .then("Check out", move |env| {
                check_out(repository, conflicts, env)
            })
            .ask(env);
    })
}

fn check_out(repository: Repository, conflicts: Conflicts, env: &mut Env<'_>) {
    let job = Job {
        title: "Checking out the conflicts".to_owned(),
        failure: "Failed to check out conflicts",
        repository,
        run: Arc::new(move |repository, cancel| {
            let hook = checkout_conflicts(repository, &conflicts, cancel)?;
            let message = "The conflicts are in the working directory. Commit once they are gone.";
            Ok(Outcome::done(with_hook(message.to_owned(), hook)))
        }),
    };
    job.start(env);
}
