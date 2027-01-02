use crate::RemoteResult;
use gitgrs_git::clean_identities;
use gix::{
    bstr::{BStr, BString},
    config::Source,
    sec::Trust,
};

/// One value of a configuration file.
pub(crate) struct Setting<'a> {
    pub section: &'static str,
    pub subsection: Option<&'a BStr>,
    pub key: &'static str,
    pub value: BString,
}

/// Write the settings into the repository's own file, and read it again. Reading
/// drops the committer that stands in for a missing one, so this sets it again.
pub(crate) fn write<'a>(
    repository: &mut gix::Repository,
    settings: impl IntoIterator<Item = Setting<'a>>,
) -> RemoteResult<()> {
    let path = repository.common_dir().join("config");
    let mut file = repository.config_file_mut(path)?;
    for setting in settings {
        file.section_mut_or_create_new(setting.section, setting.subsection)?
            .set(setting.key, &setting.value)?;
    }
    file.commit()?;
    repository.reload()?;
    name_committer(repository)
}

/// Make sure, in memory, that there is a committer whose name can be written to a log.
pub(crate) fn name_committer(repository: &mut gix::Repository) -> RemoteResult<()> {
    clean_identities(repository);
    repository.committer_or_set_generic_fallback()?;
    Ok(())
}

/// A value that is not empty, unless a repository of another user sets it. The
/// library puts some variables of this process among the values, and those are left
/// out because [`Environment`](crate::Environment) has them.
pub(crate) fn trusted(repository: &gix::Repository, key: &str) -> Option<BString> {
    repository
        .config_snapshot()
        .plumbing()
        .string_filter(key, |section| {
            section.trust == Trust::Full && section.source != Source::EnvOverride
        })
        .filter(|value| !value.is_empty())
}
