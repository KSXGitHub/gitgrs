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

/// Commit, or find out what is different from what the user has seen.
pub(super) fn attempt(
    repository: &Repository,
    request: &CommitRequest,
    cancel: &Cancel,
) -> Result<Committed, Refusal> {
    commit(repository, request, cancel).map_err(|error| {
        let mut notice = Notice::error("Failed to commit", &error);
        let (advice, is_settled) = match (&error, request.position) {
            (ChangeError::IndexMoved, _) => (
                "The list below shows it as it is now. Commit again if it is right.",
                true,
            ),
            (ChangeError::HeadMoved { .. } | ChangeError::RefMoved(_), Position::Replacing(_)) => {
                // The message in the dialog is that of the other commit.
                (
                    "To amend the commit that is there now, clear the check box and set it again.",
                    false,
                )
            }
            (ChangeError::HeadMoved { .. } | ChangeError::RefMoved(_), _) => {
                ("Commit again to go on from there.", true)
            }
            _ => {
                return Refusal {
                    notice,
                    basis: None,
                };
            }
        };
        notice.text = format!("{}. {advice}", notice.text);
        let basis = is_settled
            .then(|| Basis::read(repository, cancel).ok().map(Box::new))
            .flatten();
        Refusal { notice, basis }
    })
}
