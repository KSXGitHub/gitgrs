use crate::user::User;
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

/// A directory that is being chosen: the one that is listed, and the name of one in it.
///
/// A name need not be UTF-8, so that the text in the field is not enough to find it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Place {
    directory: PathBuf,
    /// Empty if the listed directory itself is the one.
    name: OsString,
    text: String,
    /// Whether the name was typed, and may be the start of a longer one.
    is_typed: bool,
}

/// How a directory looks in front of a name.
fn shown(directory: &Path) -> String {
    let text = directory.to_string_lossy();
    if text.ends_with('/') {
        text.into_owned()
    } else {
        format!("{text}/")
    }
}

impl Place {
    pub(super) fn new(directory: PathBuf) -> Self {
        Self {
            text: shown(&directory),
            directory,
            name: OsString::new(),
            is_typed: false,
        }
    }

    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }

    /// What is in the field.
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn name(&self) -> &OsStr {
        &self.name
    }

    /// The directory that is chosen.
    pub(super) fn path(&self) -> PathBuf {
        if self.name.is_empty() {
            self.directory.clone()
        } else {
            self.directory.join(&self.name)
        }
    }

    /// Take a directory in the listed one.
    pub(super) fn choose(&mut self, name: &OsStr) {
        self.name = name.to_owned();
        self.text = format!("{}{}", shown(&self.directory), name.to_string_lossy());
        self.is_typed = false;
    }

    /// The listed directory above the current one, if there is one.
    pub(super) fn above(&self) -> Option<Self> {
        let above = self.directory.parent()?;
        Some(Self::new(above.to_owned()))
    }

    /// Take over what the user has typed. A path that starts nowhere starts in the home
    /// directory.
    pub(super) fn edit(&mut self, text: String, user: &User) {
        let known = text.strip_prefix(&shown(&self.directory));
        match known.filter(|name| !name.contains('/')) {
            Some(name) if self.name.to_string_lossy() == name => {}
            Some(name) => self.name = name.into(),
            None => {
                let start = text.rfind('/').map(|slash| slash.saturating_add(1));
                let (directory, name) = match text.as_str() {
                    "~" => ("~", ""),
                    text => text
                        .split_at_checked(start.unwrap_or_default())
                        .unwrap_or_default(),
                };
                self.directory = user.expand(directory);
                self.name = name.into();
            }
        }
        self.text = text;
        self.is_typed = true;
    }

    /// Whether to list a directory: one that starts with what was typed, whatever the case.
    pub(super) fn admits(&self, name: &OsStr, shows_hidden: bool) -> bool {
        let name = name.to_string_lossy().to_lowercase();
        let typed = self.name.to_string_lossy().to_lowercase();
        let is_wanted = !self.is_typed || name.starts_with(&typed);
        let is_hidden = name.starts_with('.');
        is_wanted && (shows_hidden || !is_hidden || typed.starts_with('.'))
    }

    /// The text with as much added as all of these names have in common. Nothing if that
    /// adds nothing.
    pub(super) fn completed<'name>(
        &self,
        names: impl IntoIterator<Item = &'name OsStr>,
    ) -> Option<String> {
        if !self.is_typed {
            return None;
        }
        let mut names = names.into_iter().filter_map(OsStr::to_str);
        let first = names.next()?;
        let mut is_alone = true;
        let mut common = first;
        for name in names {
            is_alone = false;
            common = common_start(common, name);
        }
        let end = if is_alone { "/" } else { "" };
        let longer = format!("{}{common}{end}", shown(&self.directory));
        (longer.chars().count() > self.text.chars().count()).then_some(longer)
    }
}

/// What both texts start with.
fn common_start<'text>(one: &'text str, other: &str) -> &'text str {
    let letters = one.char_indices().zip(other.chars());
    let mut different = letters.filter(|((_, one), other)| one != other);
    let end = match different.next() {
        Some(((end, _), _)) => end,
        None => one.len().min(other.len()),
    };
    one.get(..end).unwrap_or(one)
}

#[cfg(test)]
mod tests;
