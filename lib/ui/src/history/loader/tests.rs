use super::{Change, Loader};
use crate::{history::Seen, testing::Stage};
use gitgrs_fixture::Fixture;
use gitgrs_git::{Repository, WalkRequest};
use gitgrs_history::HistoryRequest;
use pretty_assertions::assert_eq;

#[test]
fn it_is_known_how_many_commits_were_looked_at() {
    let fixture = Fixture::new();
    for subject in ["Begin", "Go on", "Go further"] {
        fixture.commit(subject);
    }
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let tip = repository.resolve("HEAD".into()).expect("it exists");
    let request = HistoryRequest {
        walk: WalkRequest {
            tips: vec![tip],
            ..WalkRequest::default()
        },
        ..HistoryRequest::default()
    };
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
