use super::seen::Seen;
use gitgrs_git::{GitError, GitResult, Range, Repository, WalkEnds, WalkRequest};
use gitgrs_history::{History, HistoryEvent, HistoryRequest, load};
use gitgrs_worker::{JobFailure, Spawner, Stream};

/// The list of commits and the job that fills it.
#[derive(Default)]
pub(crate) struct Loader {
    shown: History,
    job: Option<Job>,
    /// How many commits a filter has looked at so far.
    examined: usize,
    /// Whether the repository has changed since the list was asked for.
    pub(super) is_outdated: bool,
}

struct Job {
    events: Stream<HistoryEvent, GitError>,
    /// What takes the place of the commits on screen, which are from before this job.
    fresh: Option<History>,
    change: Change,
}

/// What another list is to the one on screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Change {
    /// It is about something else, and is shown as soon as it has a commit.
    Other,
    /// It is the same list at a later time, and waits until it has what the user sees.
    Later,
}

/// What a [`Loader`] has done since it was last asked.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    /// Whether the rows are about other commits than before.
    pub(crate) is_replaced: bool,
    pub(crate) has_grown: bool,
    pub(crate) end: Option<Result<(), JobFailure<GitError>>>,
}

/// List what is in the range, if there is one.
fn narrow(
    repository: &Repository,
    request: HistoryRequest,
    range: Option<Range>,
) -> GitResult<HistoryRequest> {
    let Some(range) = range else {
        return Ok(request);
    };
    let WalkEnds { tips, hidden } = repository.range(&range)?;
    let walk = WalkRequest {
        tips,
        hidden,
        ..request.walk
    };
    Ok(HistoryRequest { walk, ..request })
}

impl Loader {
    /// Load another list. The commits on screen stay until it can be shown.
    ///
    /// A range takes the place of the tips of the request.
    pub(crate) fn start(
        &mut self,
        spawner: &Spawner,
        repository: Repository,
        request: HistoryRequest,
        range: Option<Range>,
        change: Change,
    ) {
        self.examined = 0;
        self.is_outdated = false;
        let is_replaced_by_other = |job: &Job| job.fresh.is_some() && job.change == Change::Other;
        let change = match &self.job {
            // What is on screen is about something else even now.
            Some(job) if is_replaced_by_other(job) => Change::Other,
            _ => change,
        };
        self.job = Some(Job {
            events: spawner.stream(move |cancel, outbox| {
                let request = narrow(&repository, request, range)?;
                load(&repository, &request, cancel, |event| outbox.send(event))
            }),
            fresh: Some(History::default()),
            change,
        });
    }

    pub(crate) fn history(&self) -> &History {
        &self.shown
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn examined(&self) -> usize {
        self.examined
    }

    /// Take over what the job has found. `seen` is what the user has on screen.
    pub(crate) fn poll(&mut self, seen: &Seen) -> Progress {
        let mut progress = Progress::default();
        let Some(job) = &mut self.job else {
            return progress;
        };
        let change = job.change;
        let has_enough = |fresh: &History| {
            fresh.row_count() > 0 && (change == Change::Other || seen.fits_in(fresh))
        };
        for event in job.events.drain() {
            match event {
                HistoryEvent::Chunk(chunk) => {
                    job.fresh.as_mut().unwrap_or(&mut self.shown).push(chunk);
                    progress.has_grown = true;
                }
                HistoryEvent::Examined(count) => self.examined = count,
                HistoryEvent::Restarted => {
                    // The first rows may have come with this event. They are shown until the
                    // right ones are there, which can take seconds.
                    let first = job.fresh.replace(History::default());
                    if let Some(first) = first.filter(has_enough) {
                        self.shown = first;
                        progress.is_replaced = true;
                    }
                }
            }
        }
        progress.end = job.events.poll_end();
        let is_ready = |fresh: &mut History| progress.end.is_some() || has_enough(fresh);
        if let Some(fresh) = job.fresh.take_if(is_ready) {
            self.shown = fresh;
            progress.is_replaced = true;
        }
        progress.has_grown &= job.fresh.is_none();
        if progress.end.is_some() {
            self.job = None;
        }
        progress
    }
}

#[cfg(test)]
mod tests;
