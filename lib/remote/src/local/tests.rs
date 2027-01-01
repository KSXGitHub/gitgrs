use super::check_owner;
use crate::{RemoteError, transport::Purpose};
use gitgrs_fixture::Fixture;
use gix::{open::Options, sec::Trust};

const PUSH: Purpose = Purpose::Push { hooks: None };

/// The library finds out who owns a repository unless it is told.
#[test]
fn a_repository_of_another_user_can_be_fetched_from_and_not_pushed_to() {
    let fixture = Fixture::new();
    let open = |trust| {
        let options = Options::default().with_trust(trust);
        gix::open_opts(fixture.path(), options).expect("a repository")
    };
    let own = open(Trust::Full);
    check_owner(&own, &PUSH).expect("push");
    let foreign = open(Trust::Reduced);
    check_owner(&foreign, &Purpose::Fetch).expect("fetch");
    let error = check_owner(&foreign, &PUSH).expect_err("its hooks could do anything");
    assert!(
        matches!(&error, RemoteError::ForeignRepository { path } if path.ends_with(".git")),
        "{error:?}",
    );
}
