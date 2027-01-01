use super::{because, job::Job};
use crate::{
    dialog::Question,
    env::Env,
    operation::{self, Outcome},
    repository::Opened,
};
use gitgrs_change::{StashOutcome, drop_stash, pop_stash};
use gitgrs_git::Stash;
use std::sync::Arc;

pub(super) fn pop(opened: &Opened, stash: Stash, env: &mut Env<'_>) {
    let job = Job {
        title: format!("Pop “stash@{{{}}}”", stash.index),
        failure: "Failed to pop stash",
        repository: opened.repository.clone(),
        run: Arc::new(move |repository, cancel| {
            let message = match pop_stash(repository, &stash, cancel)? {
                StashOutcome::Restored {
                    is_index_restored: true,
                } => "The changes are back.",
                StashOutcome::Restored { .. } => "The changes are back, but none is staged.",
                StashOutcome::Conflicts(_) => {
                    "Some files have conflicts now, so the stash is still there."
                }
            };
            Ok(Outcome::done(message))
        }),
    };
    job.start(env);
}

pub(super) fn ask_to_drop(opened: &Opened, stash: Stash, env: &mut Env<'_>) {
    let repository = opened.repository.clone();
    let text = format!("The changes in “{}” will be lost.", stash.message);
    let drop = move |env: &mut Env<'_>| {
        operation::start("Dropping a stash", env, move |_, _| {
            drop_stash(&repository, &stash).map_err(because("Failed to drop stash"))?;
            Ok(Outcome::default())
        });
    };
    Question::new("Confirm stash deletion", text)
        .then("Drop", drop)
        .destructive()
        .ask(env);
}
