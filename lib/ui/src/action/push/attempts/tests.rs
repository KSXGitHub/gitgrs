use super::{messages_of, problem_of, urls_of};
use gitgrs_git::RefName;
use gitgrs_remote::{
    PushAttempt, PushReport, PushStatus, PushedRef, Rejection, RemoteError, RemoteResult, RemoteUrl,
};
use pretty_assertions::assert_eq;

fn attempt(url: &str, outcome: RemoteResult<PushStatus>) -> PushAttempt {
    let report = |status| PushReport {
        refs: vec![PushedRef {
            name: RefName::new("refs/heads/main").unwrap(),
            old: None,
            new: None,
            status,
        }],
        messages: format!("{url} says hello\n").into(),
    };
    PushAttempt {
        remote_url: RemoteUrl::parse(url).unwrap(),
        outcome: outcome.map(report),
    }
}

fn refused() -> RemoteResult<PushStatus> {
    Ok(PushStatus::Rejected(Rejection::NonFastForward))
}

fn lost() -> RemoteResult<PushStatus> {
    Err(RemoteError::ConnectionClosed)
}

#[test]
fn the_problem_at_the_only_url_is_told_as_it_is() {
    for (outcome, problem) in [
        (refused(), Rejection::NonFastForward.to_string()),
        (lost(), RemoteError::ConnectionClosed.to_string()),
    ] {
        assert_eq!(problem_of(&[attempt("/one", outcome)]), Some(problem));
    }
}

#[test]
fn a_push_to_several_urls_tells_what_happened_at_each() {
    let attempts = [
        attempt("/one", lost()),
        attempt("/two", Ok(PushStatus::Updated)),
        attempt("/three", refused()),
    ];
    let expected = format!(
        "the push did not succeed at every URL of the remote.\n/one: {}\n/two: pushed\n/three: {}",
        RemoteError::ConnectionClosed,
        Rejection::NonFastForward,
    );
    assert_eq!(problem_of(&attempts), Some(expected));
}

#[test]
fn a_complete_push_names_every_url() {
    let attempts = [
        attempt("/one", Ok(PushStatus::Updated)),
        attempt("/two", Ok(PushStatus::UpToDate)),
    ];
    assert_eq!(problem_of(&attempts), None);
    assert_eq!(urls_of(&attempts), "/one, /two");
    assert_eq!(messages_of(&attempts), "/one says hello\n/two says hello\n");
}
