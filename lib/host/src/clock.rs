use crate::Host;
use std::time::SystemTime;

pub trait Clock {
    fn now() -> SystemTime;
}

impl Clock for Host {
    fn now() -> SystemTime {
        SystemTime::now()
    }
}
