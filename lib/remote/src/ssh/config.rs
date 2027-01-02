use super::pattern::{PatternList, matches_wildcard};
use crate::Environment;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

const SYSTEM_DIRECTORY: &str = "/etc/ssh";

/// How deep files may include each other, which is the limit of OpenSSH.
const DEEPEST_INCLUDE: usize = 16;

/// The lines of the user's and of the system's `ssh_config` that apply to one
/// host, in order.
///
/// A line that OpenSSH would refuse is left out.
#[derive(Debug, Default)]
pub(super) struct Settings(Vec<Line>);

#[derive(Debug, Eq, PartialEq)]
struct Line {
    /// In lower case.
    keyword: String,
    arguments: Vec<String>,
}

impl Settings {
    /// What applies to a host by the name that the user wrote.
    pub(super) fn of_host(environment: &Environment, host: &str, user: Option<&str>) -> Self {
        let mut reader = Reader {
            host,
            user,
            home: environment.home(),
            settings: Self::default(),
        };
        if let Some(directory) = reader.home.as_ref().map(|home| home.join(".ssh")) {
            reader.read_file(&directory.join("config"), &directory, Scope::EVERY_HOST);
        }
        let system = Path::new(SYSTEM_DIRECTORY);
        reader.read_file(&system.join("ssh_config"), system, Scope::EVERY_HOST);
        reader.settings
    }

    /// The host to go to for the name that the user wrote.
    pub(super) fn host_name(&self, name: &str) -> String {
        match self.first("hostname") {
            Some(host) => host.replace("%h", name),
            None => name.to_owned(),
        }
    }

    /// The arguments of every line with this keyword.
    pub(super) fn all(&self, keyword: &str) -> impl Iterator<Item = &[String]> {
        self.0
            .iter()
            .filter(move |line| line.keyword == keyword)
            .map(|line| line.arguments.as_slice())
    }

    /// The first argument of the first line with this keyword. The lines after
    /// it have no effect.
    pub(super) fn first(&self, keyword: &str) -> Option<&str> {
        self.all(keyword)
            .next()
            .and_then(<[String]>::first)
            .map(String::as_str)
    }

    /// Whether a line with this keyword says `yes`.
    pub(super) fn is_on(&self, keyword: &str) -> bool {
        self.first(keyword)
            .is_some_and(|value| value.eq_ignore_ascii_case("yes") || value == "true")
    }
}

/// Where a file is included.
#[derive(Clone, Copy)]
struct Scope {
    /// Whether the lines around the `Include` apply to the host.
    applies: bool,
    depth: usize,
}

impl Scope {
    const EVERY_HOST: Self = Self {
        applies: true,
        depth: 0,
    };
}

struct Reader<'a> {
    host: &'a str,
    user: Option<&'a str>,
    home: Option<PathBuf>,
    settings: Settings,
}

impl Reader<'_> {
    /// Collect what applies from a file, unless there is no such file. The
    /// relative paths in it start at `directory`.
    fn read_file(&mut self, file: &Path, directory: &Path, scope: Scope) {
        let Ok(text) = fs::read(file) else {
            return;
        };
        let text = String::from_utf8_lossy(&text);
        let mut applies = scope.applies;
        for line in text.lines().filter_map(parse_line) {
            match line.keyword.as_str() {
                "host" => applies = scope.applies && self.is_host(&line.arguments),
                "match" => applies = scope.applies && self.is_match(&line.arguments),
                "include" => {
                    let scope = Scope {
                        applies,
                        depth: scope.depth.saturating_add(1),
                    };
                    self.include(&line.arguments, directory, scope);
                }
                _ if applies => self.settings.0.push(line),
                _ => (),
            }
        }
    }

    fn include(&mut self, patterns: &[String], directory: &Path, scope: Scope) {
        if scope.depth > DEEPEST_INCLUDE || !scope.applies {
            return;
        }
        for pattern in patterns {
            let pattern = match (pattern.strip_prefix("~/"), &self.home) {
                (Some(below_home), Some(home)) => home.join(below_home),
                _ => directory.join(pattern),
            };
            for file in matching_files(&pattern) {
                self.read_file(&file, directory, scope);
            }
        }
    }

    fn is_host(&self, patterns: &[String]) -> bool {
        pattern_list(patterns).matches(self.host)
    }

    /// Whether every criterion of a `Match` line is met. One that depends on
    /// more than the names of the host and the user never is.
    fn is_match(&self, criteria: &[String]) -> bool {
        let mut criteria = criteria.iter().map(String::as_str);
        let mut is_empty = true;
        while let Some(criterion) = criteria.next() {
            is_empty = false;
            let (is_inverted, criterion) = match criterion.strip_prefix('!') {
                Some(inverted) => (true, inverted),
                None => (false, criterion),
            };
            let subject = match criterion.to_ascii_lowercase().as_str() {
                "all" => continue,
                "host" => self.settings.first("hostname").unwrap_or(self.host),
                "originalhost" => self.host,
                "user" => match self.user.or_else(|| self.settings.first("user")) {
                    Some(user) => user,
                    None => return false,
                },
                _ => return false,
            };
            let patterns = criteria.next().unwrap_or_default();
            if patterns
                .split(',')
                .collect::<PatternList>()
                .matches(subject)
                == is_inverted
            {
                return false;
            }
        }
        !is_empty
    }
}

fn pattern_list(patterns: &[String]) -> PatternList {
    patterns.iter().map(String::as_str).collect()
}

/// The files that a pattern describes, sorted by name.
fn matching_files(pattern: &Path) -> Vec<PathBuf> {
    let mut found = vec![PathBuf::new()];
    for component in pattern.components() {
        let wildcard = match component {
            Component::Normal(name) => name.to_str().filter(|name| name.contains(['*', '?'])),
            _ => None,
        };
        found = match wildcard {
            Some(wildcard) => found
                .iter()
                .flat_map(|directory| matching_entries(directory, wildcard))
                .collect(),
            None => found.iter().map(|parent| parent.join(component)).collect(),
        };
    }
    found.sort();
    found
}

fn matching_entries(directory: &Path, wildcard: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    entries
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            matches_wildcard(wildcard, &name) && !name.starts_with('.')
        })
        .map(|entry| entry.path())
        .collect()
}

/// The keyword and the arguments of a line, unless it has none.
fn parse_line(line: &str) -> Option<Line> {
    let (keyword, mut rest) = take_keyword(line.trim())?;
    let mut arguments = Vec::new();
    while !rest.is_empty() && !rest.starts_with('#') {
        let (argument, after) = take_argument(rest)?;
        arguments.push(argument);
        rest = after.trim_start();
    }
    (!arguments.is_empty()).then(|| Line {
        keyword: keyword.to_ascii_lowercase(),
        arguments,
    })
}

/// A keyword, and what follows the blanks or the `=` after it.
fn take_keyword(input: &str) -> Option<(&str, &str)> {
    let (keyword, rest) = take_until(input, |character| {
        character.is_whitespace() || character == '='
    });
    if keyword.is_empty() || keyword.starts_with('#') {
        return None;
    }
    let rest = rest.trim_start();
    Some((keyword, rest.strip_prefix('=').unwrap_or(rest).trim_start()))
}

/// An argument, any part of which may be in quotes. A backslash takes the meaning from a quote,
/// from another backslash and, outside quotes, from a blank. Nothing if the quotes are not closed.
fn take_argument(input: &str) -> Option<(String, &str)> {
    let mut argument = String::new();
    let mut quote = None;
    let mut rest = input.chars();
    loop {
        let before = rest.as_str();
        let Some(character) = rest.next() else {
            return quote.is_none().then_some((argument, ""));
        };
        match character {
            '\\' => {
                let next = rest.clone().next();
                let is_escape = match next {
                    Some('\'' | '"' | '\\') => true,
                    Some(' ') => quote.is_none(),
                    _ => false,
                };
                argument.extend(next.filter(|_| is_escape).or(Some(character)));
                if is_escape {
                    rest.next();
                }
            }
            '\'' | '"' if quote.is_none() => quote = Some(character),
            _ if quote == Some(character) => quote = None,
            _ if quote.is_none() && character.is_whitespace() => return Some((argument, before)),
            _ => argument.push(character),
        }
    }
}

/// What comes before the first character that `ends` it.
fn take_until(input: &str, ends: impl Fn(char) -> bool) -> (&str, &str) {
    input
        .find(ends)
        .and_then(|end| input.split_at_checked(end))
        .unwrap_or((input, ""))
}

#[cfg(test)]
mod tests;
