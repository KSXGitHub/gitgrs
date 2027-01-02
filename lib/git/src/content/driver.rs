use super::ContentReader;
use crate::{FileVersion, GitResult};
use gix::attrs::StateRef;

/// How git compares a file, as the attribute `diff` and the configuration say.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Driver {
    /// `None` if the content decides.
    pub(super) is_binary: Option<bool>,
    pub(super) has_textconv: bool,
}

impl Driver {
    const TEXT: Self = Self {
        is_binary: Some(false),
        has_textconv: false,
    };

    const BINARY: Self = Self {
        is_binary: Some(true),
        has_textconv: false,
    };

    /// Whether the file is a text whatever it holds, and no program has to make one of it.
    pub(super) fn is_text(self) -> bool {
        self == Self::TEXT
    }
}

impl ContentReader {
    pub(super) fn driver(&mut self, version: &FileVersion) -> GitResult<Driver> {
        let platform = &mut self.platform;
        let mut found = platform.attr_stack.selected_attribute_matches(["diff"]);
        let mode = Some(version.mode.entry_kind().into());
        platform
            .attr_stack
            .at_entry(version.path.as_bstr(), mode, &self.local.objects)
            .map_err(gix::Error::from_error)?
            .matching_attributes(&mut found);
        let state = found.iter_selected().next().map(|one| one.assignment.state);
        Ok(match state {
            Some(StateRef::Set) => Driver::TEXT,
            Some(StateRef::Unset) => Driver::BINARY,
            Some(StateRef::Value(name)) => {
                let mut drivers = platform.filter.drivers().iter();
                let driver = drivers.find(|driver| driver.name == name.as_bstr());
                driver.map_or_else(Driver::default, |driver| {
                    let has_textconv = driver.binary_to_text_command.is_some();
                    Driver {
                        // The program makes a text of it.
                        is_binary: driver
                            .is_binary
                            .filter(|is_binary| !is_binary || !has_textconv),
                        has_textconv,
                    }
                })
            }
            Some(StateRef::Unspecified) | None => Driver::default(),
        })
    }
}
