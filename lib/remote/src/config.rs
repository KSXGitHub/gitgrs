use crate::RemoteResult;
use gix::bstr::{BStr, BString};

/// One value of a configuration file.
pub(crate) struct Setting<'a> {
    pub section: &'static str,
    pub subsection: Option<&'a BStr>,
    pub key: &'static str,
    pub value: BString,
}

/// Write the settings into the repository's own file, and read it again.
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
    Ok(())
}
