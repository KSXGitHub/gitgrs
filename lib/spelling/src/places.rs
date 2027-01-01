use crate::Language;
use gitgrs_host::{EnvVar, HomeDir, Host};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// Where dictionaries are looked for, and for which language.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Places {
    /// A dictionary in an earlier one hides those of the same name in the later ones.
    directories: Vec<PathBuf>,
    /// The language of the desktop.
    locale: Option<Language>,
}

/// A dictionary that can be loaded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Installed {
    pub language: Language,
    /// The file with the rules, whose name ends with `.aff`.
    pub(crate) rules: PathBuf,
    /// The file with the words, whose name ends with `.dic`.
    pub(crate) words: PathBuf,
}

impl Places {
    /// Where the dictionaries of whoever runs this program are.
    #[must_use]
    pub fn of_user() -> Self {
        Self::of_user_on::<Host>()
    }

    /// Only these directories.
    #[must_use]
    pub fn new(directories: Vec<PathBuf>, locale: Option<Language>) -> Self {
        Self {
            directories,
            locale,
        }
    }

    fn of_user_on<Sys: EnvVar + HomeDir>() -> Self {
        let variable = |name| Sys::var_os(name).filter(|value| !value.is_empty());
        let home = variable("XDG_DATA_HOME").map(PathBuf::from);
        let home = home.or_else(|| Some(Sys::home_dir()?.join(".local/share")));
        let shared = variable("XDG_DATA_DIRS");
        let shared = shared.unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
        let data = home.into_iter().chain(env::split_paths(&shared));
        // The specification has relative paths ignored.
        let data = data.filter(|directory| directory.is_absolute());
        let named =
            data.flat_map(|directory| ["hunspell", "myspell"].map(|name| directory.join(name)));
        let fixed = [
            "/usr/share/hunspell",
            "/usr/share/myspell",
            "/usr/share/myspell/dicts",
        ];
        let mut directories = Vec::new();
        for directory in named.chain(fixed.map(PathBuf::from)) {
            if !directories.contains(&directory) {
                directories.push(directory);
            }
        }
        // The first one that is set counts, even if it names no language.
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(variable);
        let locale = locale.and_then(|locale| Language::of_locale(locale.to_str()?));
        Self {
            directories,
            locale,
        }
    }

    #[must_use]
    pub fn directories(&self) -> &[PathBuf] {
        &self.directories
    }

    /// The dictionaries that are there, by name.
    #[must_use]
    pub fn installed(&self) -> Vec<Installed> {
        let mut found = BTreeMap::new();
        for directory in &self.directories {
            for installed in installed_in(directory) {
                found.entry(installed.language.clone()).or_insert(installed);
            }
        }
        found.into_values().collect()
    }

    /// The dictionary to use: the `wanted` one, or else the one for the language of the
    /// desktop, or else American English. Instead of one that is missing, this takes another
    /// one of the same language.
    #[must_use]
    pub fn choose<'list>(
        &self,
        installed: &'list [Installed],
        wanted: Option<&Language>,
    ) -> Option<&'list Installed> {
        let fallback = Language::fallback();
        let wishes = [wanted, self.locale.as_ref(), Some(&fallback)];
        wishes.into_iter().flatten().find_map(|wish| {
            let same = installed
                .iter()
                .find(|found| found.language.is_same_as(wish));
            let akin = || {
                installed
                    .iter()
                    .find(|found| found.language.is_akin_to(wish))
            };
            same.or_else(akin)
        })
    }
}

/// A directory that cannot be read holds nothing that is of use.
fn installed_in(directory: &Path) -> impl Iterator<Item = Installed> {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    entries.filter_map(|entry| {
        let rules = entry.path();
        let name = rules.file_name()?.to_str()?.strip_suffix(".aff")?;
        // The rules for hyphens have the same suffix.
        let language = Language::named(name).filter(|_| !name.starts_with("hyph_"))?;
        let words = rules.with_file_name(format!("{name}.dic"));
        (rules.is_file() && words.is_file()).then_some(Installed {
            language,
            rules,
            words,
        })
    })
}

#[cfg(test)]
mod tests;
