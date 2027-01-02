use super::{REST, Rests};
use crate::key::Service;
use std::time::{Duration, Instant};

#[test]
fn a_server_rests_for_a_while_and_no_other_does() {
    let rests = Rests::default();
    let now = Instant::now();
    assert!(!rests.is_resting(Service::GitLab, now));
    rests.begin(Service::GitLab, now);
    let last = now + REST - Duration::from_secs(1);
    assert!(rests.is_resting(Service::GitLab, last));
    assert!(!rests.is_resting(Service::GitLab, now + REST));
    assert!(!rests.is_resting(Service::GitHub, last));
}
