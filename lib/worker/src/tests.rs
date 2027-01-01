use crate::{Cancel, JobFailure, Spawner, Waker};
use pretty_assertions::assert_eq;
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(10);
/// How often a test tries to meet the moment in which something could go wrong.
const ROUNDS: usize = 20_000;

fn spawner(threads: usize) -> Spawner {
    let threads = NonZeroUsize::new(threads).expect("a positive count");
    Spawner::new(threads, Waker::new(|| {})).expect("start the threads")
}

#[test]
fn a_task_answers_once() {
    let (wake, woken) = mpsc::channel();
    let waker = Waker::new(move || wake.send(()).expect("the test listens"));
    let spawner = Spawner::new(NonZeroUsize::MIN, waker).expect("start the threads");
    let mut task = spawner.spawn(|_, _| Ok::<_, ()>(7));
    woken
        .recv_timeout(PATIENCE)
        .expect("the job wakes the frame loop");
    assert!(!task.is_finished());
    assert_eq!(task.poll(), Some(Ok(7)));
    assert!(task.is_finished());
    assert_eq!(task.poll(), None);
}

#[test]
fn a_failure_reaches_the_task() {
    let task = spawner(1).spawn(|_, _| Err::<(), _>("no such branch"));
    assert_eq!(task.wait(), Err(JobFailure::Failed("no such branch")));
}

#[test]
fn a_panic_becomes_a_failure_and_the_thread_goes_on() {
    let spawner = spawner(1);
    let index = 3;
    let broken = spawner.spawn(move |_, _| -> Result<(), ()> { panic!("index {index}") });
    assert_eq!(
        broken.wait(),
        Err(JobFailure::Panicked("index 3".to_owned())),
    );
    let broken = spawner.spawn(|_, _| -> Result<(), ()> { panic!("plain") });
    assert_eq!(broken.wait(), Err(JobFailure::Panicked("plain".to_owned())));
    assert_eq!(spawner.spawn(|_, _| Ok::<_, ()>(1)).wait(), Ok(1));
}

#[test]
fn dropping_a_task_cancels_its_job() {
    let (report, reported) = mpsc::channel();
    let (start, started) = mpsc::channel();
    let task = spawner(1).spawn(move |cancel, _| {
        start.send(()).expect("the test listens");
        while !cancel.is_cancelled() {
            thread::yield_now();
        }
        report.send("stopped").expect("the test listens");
        Ok::<_, ()>(())
    });
    started.recv_timeout(PATIENCE).expect("the job starts");
    drop(task);
    assert_eq!(reported.recv_timeout(PATIENCE), Ok("stopped"));
}

#[test]
fn a_job_can_outlive_its_task() {
    let (release, held) = mpsc::channel();
    let (report, reported) = mpsc::channel();
    let spawner = spawner(1);
    let task = spawner.spawn_waiting(move |cancel, _| {
        held.recv().expect("the test goes on");
        report
            .send(cancel.is_cancelled())
            .expect("the test listens");
        Ok::<_, ()>(())
    });
    drop(task.outlive());
    release.send(()).expect("the job waits");
    assert_eq!(reported.recv_timeout(PATIENCE), Ok(false));
}

#[test]
fn a_job_cancelled_before_it_starts_never_runs() {
    let spawner = spawner(1);
    let (release, held) = mpsc::channel::<()>();
    let blocker = spawner.spawn(move |_, _| held.recv());
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&runs);
    let late = spawner.spawn(move |_, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok::<_, ()>(())
    });
    late.cancel();
    release.send(()).expect("the blocker waits");
    assert_eq!(blocker.wait(), Ok(()));
    assert_eq!(late.wait(), Err(JobFailure::Abandoned));
    assert_eq!(runs.load(Ordering::SeqCst), 0);
}

#[test]
fn a_waiting_job_leaves_the_shared_threads_free() {
    let spawner = spawner(1);
    let (release, held) = mpsc::channel::<()>();
    let waiting = spawner.spawn_waiting(move |_, _| held.recv());
    assert_eq!(spawner.spawn(|_, _| Ok::<_, ()>(1)).wait(), Ok(1));
    release.send(()).expect("the job waits");
    assert_eq!(waiting.wait(), Ok(()));
}

#[test]
fn a_stream_ends_after_its_last_item() {
    let (wake, woken) = mpsc::channel();
    let waker = Waker::new(move || wake.send(()).expect("the test listens"));
    let spawner = Spawner::new(NonZeroUsize::MIN, waker).expect("start the threads");
    let mut stream = spawner.stream(|_, outbox| {
        outbox.send(1);
        outbox.send(2);
        Err("broken object")
    });
    // Once for each item, and once for the end.
    for _ in 0..3 {
        woken
            .recv_timeout(PATIENCE)
            .expect("the job wakes the frame loop");
    }
    assert_eq!(stream.poll_end(), None);
    assert!(!stream.is_finished());
    assert_eq!(stream.drain().collect::<Vec<_>>(), [1, 2]);
    assert_eq!(
        stream.poll_end(),
        Some(Err(JobFailure::Failed("broken object"))),
    );
    assert!(stream.is_finished());
}

#[test]
fn a_stream_can_be_cancelled_and_still_be_read() {
    let mut stream = spawner(1).stream(|cancel, outbox| {
        outbox.send("before");
        while !cancel.is_cancelled() {
            thread::yield_now();
        }
        Ok::<_, ()>(())
    });
    stream.cancel();
    let asked = Instant::now();
    let end = loop {
        if let Some(end) = stream.poll_end() {
            break end;
        }
        assert!(asked.elapsed() < PATIENCE, "the job does not stop");
        stream.drain().for_each(drop);
        thread::yield_now();
    };
    assert!(matches!(end, Ok(()) | Err(JobFailure::Abandoned)));
}

#[test]
fn a_library_sees_the_request_to_stop_too() {
    let cancel = Cancel::default();
    let shared = cancel.shared();
    let seen = || [cancel.flag(), &shared].map(|flag| flag.load(Ordering::Relaxed));
    assert_eq!(seen(), [false, false]);
    cancel.cancel();
    assert_eq!(seen(), [true, true]);
}

#[test]
fn whoever_holds_the_task_sees_its_progress() {
    let (advanced, has_advanced) = mpsc::channel();
    let task = spawner(1).spawn(move |_, progress| {
        progress.advance(3);
        advanced.send(()).expect("the test listens");
        Ok::<_, ()>(())
    });
    has_advanced.recv_timeout(PATIENCE).expect("the job begins");
    assert_eq!(task.progress().done(), 3);
}

#[test]
fn progress_is_a_fraction_once_the_total_is_known() {
    let progress = crate::Progress::default();
    progress.advance(3);
    assert_eq!(progress.fraction(), None);
    progress.set_total(4);
    assert_eq!(progress.fraction().map(crate::Fraction::get), Some(0.75));
    progress.set_done(9);
    assert_eq!(progress.fraction().map(crate::Fraction::get), Some(1.0));
    assert_eq!(progress.done(), 9);
}

/// The first one takes the longest, so that waiting for the last one alone is not enough.
#[test]
fn whoever_waits_for_the_writers_finds_every_file_changed() {
    let spawner = spawner(1);
    let changed = Arc::new(AtomicUsize::new(0));
    let (begin, begun) = mpsc::channel();
    for pause in [60, 40, 20] {
        let begin = begin.clone();
        let changed = Arc::clone(&changed);
        let task = spawner.spawn_writing(move |cancel, _| {
            begin.send(()).expect("the test listens");
            while !cancel.is_cancelled() {
                thread::yield_now();
            }
            thread::sleep(Duration::from_millis(pause));
            changed.fetch_add(1, Ordering::Relaxed);
            Ok::<_, ()>(())
        });
        begun.recv_timeout(PATIENCE).expect("the job begins");
        drop(task);
    }
    spawner.clone().wait_for_writers();
    assert_eq!(changed.load(Ordering::Relaxed), 3);
}

/// The last item can come at any moment, also while the owner asks for the end.
#[test]
fn a_stream_loses_no_item_that_comes_with_its_end() {
    let spawner = spawner(2);
    for round in 0..ROUNDS {
        let mut stream = spawner.stream(move |_, outbox| {
            outbox.send(round);
            Ok::<_, ()>(())
        });
        let mut found = Vec::new();
        loop {
            found.extend(stream.drain());
            if stream.poll_end().is_some() {
                break;
            }
        }
        assert_eq!(found, [round]);
    }
}
