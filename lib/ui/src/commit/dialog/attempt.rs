use super::basis::Basis;
use crate::notice::Notice;
use derive_more::Display;
use gitgrs_change::{ChangeError, CommitRequest, Committed, Position, commit};
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;

/// Why there is no commit.
#[derive(Display)]
#[display("{notice}")]
pub(super) struct Refusal {
    pub(super) notice: Notice,
    /// What a commit would be made from now, if it is refused because that has changed.
    pub(super) basis: Option<Box<Basis>>,
}

fn explain(error: &ChangeError, position: Position) -> Notice {
    let mut notice = Notice::error("Failed to commit", error);
    let advice = match (error, position) {
        (ChangeError::IndexMoved, _) => {
            "The list below shows it as it is now. Commit again if it is right."
        }
        // The message in the dialog is that of the other commit.
        (ChangeError::HeadMoved { .. } | ChangeError::RefMoved(_), Position::Replacing(_)) => {
            "To amend the commit that is there now, clear the check box and set it again."
        }
        (ChangeError::HeadMoved { .. } | ChangeError::RefMoved(_), _) => {
            "Commit again to go on from there."
        }
        _ => return notice,
    };
    notice.text = format!("{}. {advice}", notice.text);
    notice
}

/// Commit, or find out what is different from what the user has seen. There is no commit if
/// the user cancelled it.
pub(super) fn attempt(
    repository: &Repository,
    request: &CommitRequest,
    cancel: &Cancel,
) -> Result<Option<Committed>, Refusal> {
    let error = match commit(repository, request, cancel) {
        Ok(committed) => return Ok(Some(committed)),
        Err(error) if error.is_cancellation() => return Ok(None),
        Err(error) => error,
    };
    let has_moved = matches!(
        error,
        ChangeError::IndexMoved | ChangeError::HeadMoved { .. } | ChangeError::RefMoved(_),
    );
    let basis = has_moved.then(|| Basis::read(repository, cancel));
    Err(Refusal {
        notice: explain(&error, request.position),
        basis: basis.and_then(Result::ok).map(Box::new),
    })
}
