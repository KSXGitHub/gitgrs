use crate::Repository;
use bstr::{BStr, BString, ByteSlice};
use gix::{config::file::section::HeaderRef, sec::Trust};
use std::collections::BTreeMap;

/// What the configuration says about one of several things of the same kind, such as
/// everything under `gitg.custom-link.<name>`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ConfigGroup {
    pub name: BString,
    values: BTreeMap<String, BString>,
}

impl ConfigGroup {
    /// The value of a key in lower case, if it is there.
    #[must_use]
    pub fn value(&self, key: &str) -> Option<&BStr> {
        Some(self.values.get(key)?.as_bstr())
    }

    /// The value of a key in lower case as text.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<String> {
        Some(self.value(key)?.to_str_lossy().into_owned())
    }

    /// The value of a key in lower case, if it is a boolean.
    #[must_use]
    pub fn flag(&self, key: &str) -> Option<bool> {
        let value = self.value(key)?;
        gix::config::Boolean::try_from(value)
            .ok()
            .map(|boolean| boolean.0)
    }
}

impl Repository {
    /// The groups whose keys start with `prefix`, such as `gitg.custom-link`, in the order
    /// in which they first appear. A prefix is in lower case.
    ///
    /// The configuration of a repository that belongs to another user is left out, because
    /// a group may name a command.
    #[must_use]
    pub fn config_groups(&self, prefix: &str) -> Vec<ConfigGroup> {
        let local = self.local();
        let config = local.config_snapshot();
        let sections = config.plumbing().sections();
        let mut groups: Vec<ConfigGroup> = Vec::new();
        for section in sections.filter(|section| section.meta().trust == Trust::Full) {
            let Some(name) = group_name(&section.header(), prefix) else {
                continue;
            };
            let values = section.value_names().map(|key| {
                // A key without a value is a boolean that is true.
                let value = section.value(&key).unwrap_or_else(|| "true".into());
                (key.to_ascii_lowercase(), value)
            });
            match groups.iter_mut().find(|group| group.name == name) {
                Some(group) => group.values.extend(values),
                None => groups.push(ConfigGroup {
                    name,
                    values: values.collect(),
                }),
            }
        }
        groups
    }
}

/// What comes after `prefix` in the keys of a section. Git writes `[a.b "c"]`, `[a "b.c"]`
/// and `[a.b.c]` for the same keys.
fn group_name(header: &HeaderRef<'_>, prefix: &str) -> Option<BString> {
    let mut key = header.name().to_ascii_lowercase();
    key.push(b'.');
    key.extend_from_slice(header.subsection_name()?);
    let name = key.strip_prefix(prefix.as_bytes())?.strip_prefix(b".")?;
    (!name.is_empty()).then(|| name.into())
}

#[cfg(test)]
mod tests;
