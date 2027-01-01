use bstr::{BString, ByteSlice};
use gitgrs_remote::PushAttempt;

/// Why a push is not complete, if it is not. Where the remote has several URLs,
/// this says what happened at each of them.
pub(super) fn problem_of(attempts: &[PushAttempt]) -> Option<String> {
    let problems = attempts.iter().map(problem_at).collect::<Vec<_>>();
    if let [problem] = problems.as_slice() {
        return problem.clone();
    }
    if problems.iter().all(Option::is_none) {
        return None;
    }
    let lines = attempts.iter().zip(problems).map(|(attempt, problem)| {
        let result = problem.unwrap_or_else(|| "pushed".to_owned());
        format!("\n{}: {result}", attempt.remote_url)
    });
    Some(format!(
        "the push did not succeed at every URL of the remote.{}",
        lines.collect::<String>(),
    ))
}

/// Whether one of the repositories has what was pushed.
pub(super) fn is_pushed(attempts: &[PushAttempt]) -> bool {
    attempts
        .iter()
        .map(problem_at)
        .any(|problem| problem.is_none())
}

fn problem_at(attempt: &PushAttempt) -> Option<String> {
    match &attempt.outcome {
        Ok(report) => report
            .rejected()
            .next()
            .map(|(_, rejection)| rejection.to_string()),
        Err(error) => Some(error.to_string()),
    }
}

/// What all the servers said.
pub(super) fn messages_of(attempts: &[PushAttempt]) -> String {
    let mut messages = BString::default();
    for report in attempts.iter().flat_map(|attempt| &attempt.outcome) {
        messages.extend_from_slice(&report.messages);
    }
    messages.to_str_lossy().into_owned()
}

pub(super) fn urls_of(attempts: &[PushAttempt]) -> String {
    let urls = attempts
        .iter()
        .map(|attempt| attempt.remote_url.to_string());
    urls.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests;
