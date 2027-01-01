use super::run_all;
use pretty_assertions::assert_eq;
use std::{num::NonZeroUsize, sync::Mutex};

#[test]
fn every_job_runs_once() {
    for threads in [1, 3, 50] {
        let done = Mutex::new(Vec::new());
        let threads = NonZeroUsize::new(threads).unwrap();
        run_all((0..20).collect(), threads, |job: i32| {
            done.lock().unwrap().push(job);
        });
        let mut done = done.into_inner().unwrap();
        done.sort_unstable();
        assert_eq!(done, (0..20).collect::<Vec<_>>());
    }
}
