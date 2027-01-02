/// The number of an event, which a request that the event caused has to name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Serial(pub(super) u32);
