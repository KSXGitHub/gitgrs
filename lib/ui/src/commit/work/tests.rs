use super::{Change, Running, Work};
use crate::{commit::tests::opened, operation::Outcome, testing::Stage};
use gitgrs_change::{ChangeError, ChangeResult, Unrestored};
use gitgrs_fixture::Fixture;
use gitgrs_git::{GitError, Repository};
use gitgrs_worker::Cancel;
use std::{sync::mpsc::channel, thread, time::Duration};

/// Wait for the running change, and draw what it has to say.
fn finish(work: &mut Work, stage: &mut Stage) {
    while work.is_busy() {
        stage.act(|env| {
            work.poll(env);
        });
        thread::sleep(Duration::from_millis(1));
    }
    stage.frame();
    stage.frame();
}

/// Cancel a change that ends with `error`, with another one behind it, and see how that ends.
fn cancel(error: impl FnOnce() -> ChangeError + Send + 'static) -> Stage {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let mut stage = opened(&fixture);
    let mut work = Work::default();
    let (begin, has_begun) = channel();
    let until_cancelled = move |_: &_, cancel: &Cancel| {
        begin.send(()).expect("somebody waits for it");
        while !cancel.is_cancelled() {
            thread::sleep(Duration::from_millis(1));
        }
        Err(error())
    };
    let next = |_: &_, _: &_| -> ChangeResult<Outcome> { panic!("it relied on the other one") };
    stage.act(|env| {
        work.push(
            &repository,
            Change::new("One", "One failed", until_cancelled),
            env,
        );
        work.push(&repository, Change::new("Two", "Two failed", next), env);
    });
    has_begun.recv().expect("it begins");
    work.running.as_ref().expect("it runs").task.cancel();
    finish(&mut work, &mut stage);
    assert!(work.waiting.is_empty());
    stage
}

#[test]
fn what_could_not_be_put_back_is_said_after_cancelling() {
    let stage = cancel(|| ChangeError::Unrestored {
        cause: Box::new(ChangeError::Cancelled),
        unrestored: vec![Unrestored {
            path: "lost".into(),
            kept_as: None,
            source: Box::new(ChangeError::NothingToAbort),
        }],
    });
    assert!(
        stage.shows("lost could not be restored"),
        "{:#?}",
        stage.texts(),
    );
}

#[test]
fn a_change_that_was_just_cancelled_says_nothing() {
    for error in [|| ChangeError::Cancelled, || GitError::Cancelled.into()] {
        assert!(!cancel(error).shows("One failed"));
    }
}

#[test]
fn a_change_that_was_cancelled_before_it_began_says_nothing() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let held = stage.hold_jobs();
    let mut work = Work::default();
    stage.act(|env| {
        let task = env.spawner.spawn(|_, _| panic!("it never begins"));
        task.cancel();
        work.running = Some(Running {
            title: "One",
            failure: "One failed",
            is_harmless: true,
            since: None,
            task,
        });
    });
    drop(held);
    finish(&mut work, &mut stage);
    assert!(!stage.shows("Something in gitgrs went wrong"));
}
