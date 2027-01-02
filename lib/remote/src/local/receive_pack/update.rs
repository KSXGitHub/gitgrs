use super::Received;
use crate::{RemoteResult, push::Command, ref_names::Obstacle};
use gix::{
    Repository,
    refs::{
        FullName, Target,
        transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog},
    },
};

/// Carry out the commands that are not refused, either all of them or none. Only a
/// failure to write the refs can stop between two of them, and then those that have
/// moved are not refused.
pub(super) fn apply(repository: &Repository, commands: &mut [Received]) {
    let accepted = commands.iter().filter(|received| !received.is_refused());
    let accepted = accepted.map(|received| &received.command);
    let Err(error) = write(repository, &accepted.collect::<Vec<_>>()) else {
        return;
    };
    let reason = format!("failed to update ref: {error}");
    for received in commands {
        if !is_done(repository, &received.command) {
            received.refusal.get_or_insert_with(|| reason.clone());
        }
    }
}

fn write(repository: &Repository, commands: &[&Command]) -> RemoteResult<()> {
    let created = commands
        .iter()
        .filter(|command| command.old.is_none())
        .filter(|command| command.new.is_some())
        .map(|command| &command.name);
    if let Some(obstacle) = Obstacle::find(repository, created)? {
        return Err(obstacle.into());
    }
    let edits = commands.iter().map(|command| edit(command));
    repository.edit_references(edits.collect::<Vec<_>>())?;
    Ok(())
}

fn is_done(repository: &Repository, command: &Command) -> bool {
    match repository.try_find_reference(command.name.as_bstr()) {
        Ok(Some(mut reference)) => reference
            .follow_to_object()
            .is_ok_and(|id| command.new == Some(id.detach())),
        Ok(None) => command.new.is_none(),
        Err(_) => false,
    }
}

fn edit(command: &Command) -> RefEdit {
    let expected = match command.old {
        Some(old) => PreviousValue::MustExistAndMatch(Target::Object(old)),
        None => PreviousValue::MustNotExist,
    };
    let change = match command.new {
        Some(new) => Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: "push".into(),
            },
            expected,
            new: Target::Object(new),
        },
        None => Change::Delete {
            expected,
            log: RefLog::AndReference,
        },
    };
    RefEdit {
        // Pushing to a symbolic ref updates what it points at.
        deref: command.new.is_some(),
        change,
        name: FullName::from(command.name.clone()),
    }
}
