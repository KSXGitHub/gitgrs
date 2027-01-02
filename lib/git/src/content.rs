pub use driver::HeadingSource;

use crate::{
    FileChange, FileVersion, GitError, GitResult, RepoPath, Repository, Source, TextEncoding,
    encoding::encoding_of, error::system_error, regular_file::check_git_files,
};
use bstr::ByteSlice;
use gix::{
    diff::blob::{
        Platform, ResourceKind,
        pipeline::{Mode, WorktreeRoots},
        platform::resource::Data,
    },
    filter::plumbing::pipeline::CrlfRoundTripCheck,
};
use std::path::Path;

mod driver;
mod work_dir;

/// What a file holds, as git compares it: a file in the working directory has gone
/// through the filters that staging it would apply.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Content {
    #[default]
    Missing,
    Text(Vec<u8>),
    /// What the `textconv` program of its type made of it. Its lines are not those of the
    /// file.
    Converted(Vec<u8>),
    /// Not text.
    Binary {
        size: u64,
    },
    /// It has more bytes than `core.bigFileThreshold`, so that nobody has looked at them.
    TooLarge {
        size: u64,
    },
}

/// Reads the contents of one file after another.
pub struct ContentReader {
    local: gix::Repository,
    platform: Platform,
}

impl Repository {
    /// # Errors
    ///
    /// If the configuration or the attributes cannot be read.
    pub fn content_reader(&self) -> GitResult<ContentReader> {
        let local = self.local();
        check_git_files(&local)?;
        // A root makes the library look for `.gitattributes` in the working directory.
        let roots = WorktreeRoots {
            old_root: None,
            new_root: local.workdir().map(Path::to_owned),
        };
        let mut platform =
            local.diff_resource_cache(Mode::ToGitUnlessBinaryToTextIsPresent, roots)?;
        // `core.safecrlf` can forbid to stage a file, but not to look at it.
        let filter = platform.filter.worktree_filter.options_mut();
        filter.crlf_roundtrip_check = CrlfRoundTripCheck::Skip;
        Ok(ContentReader { local, platform })
    }

    /// The bytes of a file as they are, with no filter applied.
    ///
    /// # Errors
    ///
    /// If the file cannot be read.
    pub fn raw_content(&self, version: &FileVersion) -> GitResult<Vec<u8>> {
        match version.source {
            Source::Blob(blob) => {
                let local = self.local();
                let mut blob = local.find_blob(blob.object_id())?;
                Ok(blob.take_data())
            }
            Source::Commit(commit) => Ok(submodule_text(&commit.to_string())),
            Source::WorkDir => {
                let path = self.work_dir()?.join(version.path.as_path());
                work_dir::read_raw(path, version.mode)
            }
        }
    }

    /// How many bytes [`Self::raw_content`] would return, without reading them.
    ///
    /// # Errors
    ///
    /// If the file cannot be found.
    pub fn raw_size(&self, version: &FileVersion) -> GitResult<u64> {
        match version.source {
            Source::Blob(blob) => Ok(self.local().find_header(blob.object_id())?.size()),
            Source::Commit(_) => Ok(self.raw_content(version)?.len() as u64),
            Source::WorkDir => {
                let path = self.work_dir()?.join(version.path.as_path());
                let metadata = path.symlink_metadata();
                let metadata = metadata.map_err(|source| GitError::File { path, source })?;
                Ok(metadata.len())
            }
        }
    }
}

impl ContentReader {
    /// What [`Repository::text_encoding`] says.
    ///
    /// # Errors
    ///
    /// If the attributes cannot be read.
    pub fn text_encoding(&self, path: &RepoPath, bytes: &[u8]) -> GitResult<TextEncoding> {
        encoding_of(&self.local, path, bytes)
    }

    /// The old and the new content of a file.
    ///
    /// # Errors
    ///
    /// If the file cannot be read or a filter fails.
    pub fn read(&mut self, change: &FileChange) -> GitResult<(Content, Content)> {
        let old = self.read_version(change.old.as_ref(), ResourceKind::OldOrSource)?;
        let new = self.read_version(change.new.as_ref(), ResourceKind::NewOrDestination)?;
        self.platform.clear_resource_cache_keep_allocation();
        Ok((old, new))
    }

    fn read_version(
        &mut self,
        version: Option<&FileVersion>,
        kind: ResourceKind,
    ) -> GitResult<Content> {
        let Some(version) = version else {
            return Ok(Content::Missing);
        };
        match version.source {
            Source::Commit(commit) => Ok(Content::Text(submodule_text(&commit.to_string()))),
            Source::WorkDir => self.read_work_dir(version),
            Source::Blob(blob) if self.driver(version)?.is_text() => {
                let mut blob = self.local.find_blob(blob.object_id())?;
                Ok(Content::Text(blob.take_data()))
            }
            Source::Blob(_) => self.convert(version, kind),
        }
    }

    /// Let the library read a file and make a text of it.
    fn convert(&mut self, version: &FileVersion, kind: ResourceKind) -> GitResult<Content> {
        let id = match version.source {
            Source::Blob(blob) => Some(blob.object_id()),
            Source::Commit(_) | Source::WorkDir => None,
        };
        // With a root, the library reads the working directory even if it is given the id.
        let root = self.local.workdir().filter(|_| id.is_none());
        let root = root.map(Path::to_owned);
        let roots = &mut self.platform.filter.roots;
        match kind {
            ResourceKind::OldOrSource => roots.old_root = root,
            ResourceKind::NewOrDestination => roots.new_root = root,
        }
        let (path, mode) = (version.path.as_bstr(), version.mode.entry_kind());
        let set = self
            .platform
            .set_resource(id, mode, path, kind, &self.local.objects);
        set.map_err(|error| {
            let error = gix::Error::from(error);
            let path = self.local.workdir().filter(|_| id.is_none());
            let path = path.map(|root| root.join(version.path.as_path()));
            match path.zip(system_error(&error)) {
                Some((path, source)) => GitError::File { path, source },
                None => error.into(),
            }
        })?;
        let threshold = self.platform.filter.options.large_file_threshold_bytes;
        let resource = self.platform.resource(kind);
        Ok(match resource.map(|resource| resource.data) {
            None | Some(Data::Missing) => Content::Missing,
            Some(Data::Binary { size }) if threshold > 0 && size > threshold => {
                Content::TooLarge { size }
            }
            Some(Data::Binary { size }) => Content::Binary { size },
            Some(Data::Buffer {
                buf,
                is_derived: true,
            }) => Content::Converted(buf.to_vec()),
            Some(Data::Buffer {
                buf,
                is_derived: false,
            }) => Content::Text(buf.to_vec()),
        })
    }
}

/// What git compares in the place of a submodule.
fn submodule_text(commit: &str) -> Vec<u8> {
    format!("Subproject commit {commit}\n").into_bytes()
}

/// Whether git treats a file with these bytes as binary unless told otherwise.
#[must_use]
pub fn looks_binary(bytes: &[u8]) -> bool {
    let start = bytes.get(..INSPECTED).unwrap_or(bytes);
    start.find_byte(0).is_some()
}

const INSPECTED: usize = 8000;

#[cfg(test)]
mod tests;
