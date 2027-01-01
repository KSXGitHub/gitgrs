use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[cfg(test)]
mod tests;

/// Run an operation and turn a panic into its message.
///
/// What the operation was changing stays as the panic left it.
pub(crate) fn caught<Output>(operation: impl FnOnce() -> Output) -> Result<Output, String> {
    catch_unwind(AssertUnwindSafe(operation)).map_err(|payload| message(&*payload))
}

fn message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(ToString::to_string))
        .unwrap_or_else(|| "unknown error".to_owned())
}
