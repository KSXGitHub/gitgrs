//! Reading the list of repositories that Gitg keeps, which is a file of bookmarks in XBEL.

use crate::{Project, Projects, StoreError};
use std::{
    ffi::OsString,
    fs,
    io::ErrorKind,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use take::{Attribute, take_markup, take_text};

mod take;

/// The projects in a file of bookmarks. There are none without a file.
pub(crate) fn read_bookmarks(file: &Path) -> Result<Projects, StoreError> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(reason) if reason.kind() == ErrorKind::NotFound => return Ok(Projects::default()),
        Err(reason) => return Err(StoreError::new(file.to_owned(), &reason)),
    };
    let projects = parse_bookmarks(&text);
    projects.ok_or_else(|| StoreError::new(file.to_owned(), &"this is not a list of bookmarks"))
}

fn parse_bookmarks(text: &str) -> Option<Projects> {
    let mut projects = Projects::default();
    let (_, mut rest) = take_text(text);
    while !rest.is_empty() {
        let (markup, after) = take_markup(rest)?;
        if let Some(Project { path, opened }) = markup.attributes_of("bookmark").and_then(project) {
            projects.touch(path.as_ref(), opened);
        }
        (_, rest) = take_text(after);
    }
    Some(projects)
}

/// The project that a bookmark with these attributes stands for, if it is a file on this
/// computer.
fn project(attributes: &[Attribute<'_>]) -> Option<Project> {
    let value = |name| {
        let mut attributes = attributes.iter();
        attributes.find(|attribute| attribute.name == name)
    };
    let path = file_of_uri(&value("href")?.text())?;
    let opened = value("visited")
        .map(Attribute::text)
        .map(|time| time.parse::<jiff::Timestamp>())
        .and_then(Result::ok);
    Some(Project {
        path: path.into(),
        opened: opened.map(jiff::Timestamp::as_second).unwrap_or_default(),
    })
}

fn file_of_uri(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let path = PathBuf::from(OsString::from_vec(decode_percent(path)));
    path.is_absolute().then_some(path)
}

fn decode_percent(text: &str) -> Vec<u8> {
    let mut decoded = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let escaped = take_escaped(rest);
        let (byte, after) = escaped.unwrap_or((*first, after));
        decoded.push(byte);
        rest = after;
    }
    decoded
}

/// A byte that is spelled as a percent sign and two hexadecimal digits.
fn take_escaped(input: &[u8]) -> Option<(u8, &[u8])> {
    let (digits, rest) = input.strip_prefix(b"%")?.split_at_checked(2)?;
    let digits = str::from_utf8(digits).ok()?;
    // `from_str_radix` takes a sign as well.
    let is_number = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let byte = is_number.then(|| u8::from_str_radix(digits, 16).ok())??;
    Some((byte, rest))
}

#[cfg(test)]
mod tests;
