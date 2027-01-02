//! Reading the working directory, where anything can stand at the path of a file.

use super::{Content, ContentReader, looks_binary};
use crate::{FileMode, FileVersion, GitError, GitResult, regular_file::open_regular_file};
use gix::{
    attrs::StateRef, diff::blob::ResourceKind, filter::plumbing::pipeline::convert::ToGitOutcome,
};
use std::{
    fs, io,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// How git compares the files of a path.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Driver {
    is_binary: Option<bool>,
    has_textconv: bool,
}

/// The bytes of a file, or the path that a symbolic link points at.
pub(super) fn read_raw(path: PathBuf, mode: FileMode) -> GitResult<Vec<u8>> {
    if mode == FileMode::Symlink {
        return read_link(path);
    }
    let mut bytes = Vec::new();
    let mut file = open_regular_file(&path)?;
    match file.read_to_end(&mut bytes) {
        Ok(_) => Ok(bytes),
        Err(source) => Err(GitError::File { path, source }),
    }
}

fn read_link(path: PathBuf) -> GitResult<Vec<u8>> {
    match fs::read_link(&path) {
        Ok(target) => Ok(target.as_os_str().as_bytes().to_vec()),
        Err(source) => Err(GitError::File { path, source }),
    }
}

fn is_absent(error: &GitError) -> bool {
    use io::ErrorKind::{NotADirectory, NotFound};
    let GitError::File { source, .. } = error else {
        return false;
    };
    matches!(source.kind(), NotFound | NotADirectory)
}

impl ContentReader {
    /// Read a file of the working directory as it would be staged.
    pub(super) fn read_work_dir(&mut self, version: &FileVersion) -> GitResult<Content> {
        let root = self.local.workdir().ok_or(GitError::Bare)?;
        let path = root.join(version.path.as_path());
        let content = if version.mode == FileMode::Symlink {
            read_link(path).map(Content::Text)
        } else {
            self.read_file(version, &path)
        };
        match content {
            Err(error) if is_absent(&error) => Ok(Content::Missing),
            content => content,
        }
    }

    fn read_file(&mut self, version: &FileVersion, path: &Path) -> GitResult<Content> {
        let mut file = open_regular_file(path)?;
        let fail = |source| GitError::File {
            path: path.to_owned(),
            source,
        };
        let size = file.metadata().map_err(fail)?.len();
        let driver = self.driver(version)?;
        let threshold = self.platform.filter.options.large_file_threshold_bytes;
        let may_be_binary = driver.is_binary.unwrap_or(true);
        if may_be_binary && threshold > 0 && size > threshold {
            return Ok(Content::TooLarge { size });
        }
        if driver.is_binary.unwrap_or(false) {
            return Ok(Content::Binary { size });
        }
        if driver.has_textconv {
            // The program opens the file itself.
            return self.convert(version, ResourceKind::NewOrDestination);
        }
        let platform = &mut self.platform;
        let entry = platform.attr_stack.at_entry(
            version.path.as_bstr(),
            Some(version.mode.entry_kind().into()),
            &self.local.objects,
        );
        let entry = entry.map_err(fail)?;
        let converted = platform.filter.worktree_filter.convert_to_git(
            &mut file,
            version.path.as_path(),
            &mut |_, attributes| {
                entry.matching_attributes(attributes);
            },
            &mut |_| Ok(None),
        )?;
        let bytes = match converted {
            ToGitOutcome::Buffer(bytes) => bytes.to_vec(),
            mut stream => {
                let mut bytes = Vec::new();
                stream.read_to_end(&mut bytes).map_err(fail)?;
                bytes
            }
        };
        let is_binary = driver.is_binary.unwrap_or_else(|| looks_binary(&bytes));
        Ok(if is_binary {
            Content::Binary {
                size: bytes.len() as u64,
            }
        } else {
            Content::Text(bytes)
        })
    }

    /// What the attribute `diff` and the configuration say about a file.
    fn driver(&mut self, version: &FileVersion) -> GitResult<Driver> {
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
            Some(StateRef::Unset) => Driver {
                is_binary: Some(true),
                ..Driver::default()
            },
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
            _ => Driver::default(),
        })
    }
}
