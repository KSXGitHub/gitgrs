use super::{COLLECTION, Syntax, aliases};
use crate::languages;
use std::iter;

/// The extensions of templates, which say less about a file than the extension before.
const TEMPLATES: [&str; 3] = [".tmpl", ".gotmpl", ".tpl"];

/// How two names are compared.
type Comparison = fn(&str, &str) -> bool;

impl Syntax {
    /// The syntax of a file whose extension two languages share, by how its first line starts.
    pub(super) fn of_shared_extension(name: &str, first_line: &str) -> Option<Self> {
        let (_, extension) = name.rsplit_once('.')?;
        let line = first_line.trim_start();
        let (.., syntax) = aliases::SHARED.iter().find(|(shared, start, _)| {
            extension.eq_ignore_ascii_case(shared) && line.starts_with(start)
        })?;
        Self::named(syntax)
    }

    /// The syntax of a file by its whole name or what follows one of the dots in it.
    pub(super) fn of_file_name(name: &str) -> Option<Self> {
        let template = TEMPLATES.iter().find_map(|end| name.strip_suffix(end));
        template
            .and_then(Self::of_known_file_name)
            .filter(|syntax| !["HTML", "Plain Text"].contains(&syntax.name()))
            .or_else(|| Self::of_known_file_name(name))
            .or_else(|| Self::of_stem(name))
    }

    /// The syntax of a file such as `config.yaml.example` or `Dockerfile.dev`, whose last
    /// extension is not known. What locks a file has a notation of its own.
    fn of_stem(name: &str) -> Option<Self> {
        let (stem, extension) = name.rsplit_once('.')?;
        if extension == "lock" {
            return None;
        }
        if stem.contains('.') {
            return Self::of_file_name(stem);
        }
        let is_capitalised =
            stem.starts_with(char::is_uppercase) && stem.contains(char::is_lowercase);
        is_capitalised
            .then(|| Self::matching(stem, str::eq))
            .flatten()
    }

    fn of_known_file_name(name: &str) -> Option<Self> {
        let suffixes = || {
            let after_dots = name
                .match_indices('.')
                .filter_map(|(dot, _)| name.get(dot.saturating_add(1)..));
            iter::once(name).chain(after_dots)
        };
        suffixes()
            .find_map(|suffix| Self::matching(suffix, str::eq))
            .or_else(|| suffixes().find_map(Self::of_extension))
    }

    /// The syntax of an extension or a whole name, whatever its case.
    pub(super) fn of_extension(extension: &str) -> Option<Self> {
        Self::matching(extension, str::eq_ignore_ascii_case)
    }

    /// The syntax that has `name` among its names and extensions.
    fn matching(name: &str, is_same: Comparison) -> Option<Self> {
        let is_among = |names: &str| names.split_whitespace().any(|known| is_same(known, name));
        let described = || {
            let mut languages = languages::ALL.iter();
            languages.position(|language| is_among(language.files))
        };
        let alias = || {
            let mut aliases = aliases::FILES.iter();
            aliases.find(|(_, names)| is_among(names))
        };
        let collected = || {
            let mut syntaxes = COLLECTION.syntaxes().iter();
            syntaxes.rfind(|syntax| {
                let mut names = syntax.file_extensions.iter();
                names.any(|known| is_same(known, name))
            })
        };
        described()
            .map(Self::Described)
            .or_else(|| alias().and_then(|(syntax, _)| Self::named(syntax)))
            .or_else(|| collected().map(Self::Collected))
    }
}
