use super::{Change, Job, Loader};
use crate::{history::Seen, testing::Stage};
use gitgrs_fixture::Fixture;
use gitgrs_git::{Repository, WalkRequest};
use gitgrs_history::{History, HistoryEvent, HistoryRequest, load};
use pretty_assertions::assert_eq;
use std::sync::mpsc::channel;

fn from_head(repository: &Repository) -> HistoryRequest {
    let tip = repository.resolve("HEAD".into()).expect("it exists");
    HistoryRequest {
        walk: WalkRequest {
            tips: vec![tip],
            ..WalkRequest::default()
        },
        ..HistoryRequest::default()
    }
}

#[test]
fn it_is_known_how_many_commits_were_looked_at() {
    let fixture = Fixture::new();
    for subject in ["Begin", "Go on", "Go further"] {
        fixture.commit(subject);
    }
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let request = from_head(&repository);
    let mut loader = Loader::default();
    let mut stage = Stage::open(&fixture);
    let jobs = stage.hold_jobs();
    stage.act(|env| loader.start(env.spawner, repository, request, None, Change::Other));
    loader.poll(&Seen::default());
    assert!(loader.is_loading());
    assert_eq!(loader.examined(), 0);
    drop(jobs);
    stage.finish_jobs();
    loader.poll(&Seen::default());
    assert!(!loader.is_loading());
    assert_eq!(loader.examined(), 3);
}

#[test]
fn the_first_rows_are_shown_while_the_list_starts_again() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let request = from_head(&repository);
    let (sent, was_sent) = channel();
    let (go_on, may_go_on) = channel::<()>();
    let mut loader = Loader::default();
    let mut stage = Stage::open(&fixture);
    stage.act(|env| {
        let events = env.spawner.stream(move |cancel, outbox| {
            load(&repository, &request, cancel, |event| outbox.send(event))?;
            outbox.send(HistoryEvent::Restarted);
            sent.send(()).expect("the test waits");
            // An error means that the test is over.
            let _ = may_go_on.recv();
            Ok(())
        });
        loader.job = Some(Job {
            events,
            fresh: Some(History::default()),
            change: Change::Later,
        });
    });
    was_sent.recv().expect("the job sends its rows");
    let progress = loader.poll(&Seen::default());
    assert!(progress.is_replaced);
    assert!(loader.is_loading());
    assert_eq!(loader.history().row_count(), 1);
    drop(go_on);
}
