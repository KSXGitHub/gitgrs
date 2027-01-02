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
}

struct Job {
    events: Stream<HistoryEvent, GitError>,
    /// Whether the commits on screen are from before this job.
    is_outdated: bool,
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
    /// Load another list. The commits on screen stay until the first new ones are there.
    ///
    /// A range takes the place of the tips of the request.
    pub(crate) fn start(
        &mut self,
        spawner: &Spawner,
        repository: Repository,
        request: HistoryRequest,
        range: Option<Range>,
    ) {
        self.examined = 0;
        self.job = Some(Job {
            events: spawner.stream(move |cancel, outbox| {
                let request = narrow(&repository, request, range)?;
                load(&repository, &request, cancel, |event| outbox.send(event))
            }),
            is_outdated: true,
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

    pub(crate) fn poll(&mut self) -> Progress {
        let mut progress = Progress::default();
        let Some(job) = &mut self.job else {
            return progress;
        };
        for event in job.events.drain() {
            match event {
                HistoryEvent::Chunk(chunk) => {
                    if job.is_outdated {
                        self.shown = History::default();
                        progress.is_replaced = true;
                    }
                    job.is_outdated = false;
                    self.shown.push(chunk);
                    progress.has_grown = true;
                }
                HistoryEvent::Examined(count) => self.examined = count,
                HistoryEvent::Restarted => job.is_outdated = true,
            }
        }
        progress.end = job.events.poll_end();
        if progress.end.is_some() {
            if job.is_outdated {
                self.shown = History::default();
                progress.is_replaced = true;
            }
            self.job = None;
        }
        progress
    }
}

#[cfg(test)]
mod tests;
