use super::ContentReader;
use crate::{FileChange, FileVersion, GitResult};
use bstr::BString;
use gix::attrs::StateRef;

/// What the attribute `diff` says.
enum Attribute {
    Unspecified,
    Set,
    Unset,
    Driver(BString),
}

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

/// Where the headings of the hunks of a file come from, if the attribute `diff` names a driver.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HeadingSource {
    /// The driver, which git knows some languages by.
    pub driver: BString,
    /// The value of `diff.<driver>.xfuncname`, which beats what git knows.
    pub patterns: Option<BString>,
}

impl ContentReader {
    /// Find out which lines head the hunks of a file. The old version decides, unless it names
    /// no driver.
    ///
    /// # Errors
    ///
    /// If the attributes cannot be read.
    pub fn heading_source(&mut self, change: &FileChange) -> GitResult<Option<HeadingSource>> {
        for version in [&change.old, &change.new].into_iter().flatten() {
            let Attribute::Driver(driver) = self.attribute(version)? else {
                continue;
            };
            let key = format!("diff.{driver}.xfuncname");
            let patterns = self.local.config_snapshot().string(key.as_str());
            return Ok(Some(HeadingSource { driver, patterns }));
        }
        Ok(None)
    }

    pub(super) fn driver(&mut self, version: &FileVersion) -> GitResult<Driver> {
        let name = match self.attribute(version)? {
            Attribute::Set => return Ok(Driver::TEXT),
            Attribute::Unset => return Ok(Driver::BINARY),
            Attribute::Unspecified => return Ok(Driver::default()),
            Attribute::Driver(name) => name,
        };
        let mut drivers = self.platform.filter.drivers().iter();
        let Some(driver) = drivers.find(|driver| driver.name == name) else {
            return Ok(Driver::default());
        };
        let has_textconv = driver.binary_to_text_command.is_some();
        Ok(Driver {
            // The program makes a text of it.
            is_binary: driver
                .is_binary
                .filter(|is_binary| !is_binary || !has_textconv),
            has_textconv,
        })
    }

    fn attribute(&mut self, version: &FileVersion) -> GitResult<Attribute> {
        let attributes = &mut self.platform.attr_stack;
        let mut found = attributes.selected_attribute_matches(["diff"]);
        let mode = Some(version.mode.entry_kind().into());
        attributes
            .at_entry(version.path.as_bstr(), mode, &self.local.objects)
            .map_err(gix::Error::from_error)?
            .matching_attributes(&mut found);
        let state = found.iter_selected().next().map(|one| one.assignment.state);
        Ok(match state {
            Some(StateRef::Set) => Attribute::Set,
            Some(StateRef::Unset) => Attribute::Unset,
            Some(StateRef::Value(name)) => Attribute::Driver(name.as_bstr().to_owned()),
            Some(StateRef::Unspecified) | None => Attribute::Unspecified,
        })
    }
}
