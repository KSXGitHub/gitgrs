//! What the first line says about the language of a file.

/// What stands on both sides of a mode for Emacs.
const EMACS_MARK: &str = "-*-";

/// The mode that a line like `# vim: ft=sh` or `# -*- mode: sh -*-` asks an editor for.
pub(super) fn take_mode(line: &str) -> Option<&str> {
    emacs_mode(line).or_else(|| vim_mode(line))
}

/// The program that a line like `#!/usr/bin/env -S deno run` starts, without its version.
pub(super) fn take_interpreter(line: &str) -> Option<&str> {
    let mut words = line.strip_prefix("#!")?.split_whitespace();
    let program = base_name(words.next()?);
    let program = if program == "env" {
        // An option or a variable comes before the program.
        let program = words.find(|word| !word.starts_with('-') && !word.contains('='));
        base_name(program?)
    } else {
        program
    };
    let is_version = |character: char| character.is_ascii_digit() || ".-".contains(character);
    Some(program.trim_end_matches(is_version))
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn emacs_mode(line: &str) -> Option<&str> {
    let (_, settings) = line.split_once(EMACS_MARK)?;
    let (settings, _) = settings.split_once(EMACS_MARK)?;
    let mode = if settings.contains(':') {
        settings.split(';').find_map(|setting| {
            let (name, value) = setting.split_once(':')?;
            name.trim().eq_ignore_ascii_case("mode").then_some(value)
        })
    } else {
        Some(settings)
    };
    mode.map(str::trim).filter(|mode| !mode.is_empty())
}

/// Vim reads its settings from the first marker that follows a space or starts the line.
fn vim_mode(line: &str) -> Option<&str> {
    let starts = line
        .char_indices()
        .filter(|(_, character)| character.is_whitespace())
        .map(|(start, character)| start.saturating_add(character.len_utf8()));
    let starts = [0].into_iter().chain(starts);
    let options = starts
        .filter_map(|start| line.get(start..))
        .find_map(take_vim_marker)?;
    // This passes over the `set` in `vim: set ft=sh:` as it does over any other option.
    options
        .split(|character: char| character == ':' || character.is_whitespace())
        .find_map(mode_of_option)
}

/// Take a marker such as `vim:` or `vim>=800:` from the start.
fn take_vim_marker(input: &str) -> Option<&str> {
    let names = ["vim", "Vim", "vi", "ex"];
    let rest = names
        .into_iter()
        .find_map(|name| input.strip_prefix(name))?;
    let rest = rest.trim_start_matches(['<', '=', '>']);
    let rest = rest.trim_start_matches(|character: char| character.is_ascii_digit());
    rest.strip_prefix(':')
}

/// The type in an option such as `ft=sh`.
fn mode_of_option(option: &str) -> Option<&str> {
    let (name, value) = option.split_once('=')?;
    // A file may have several types, such as `yaml.ansible`.
    let value = value.split('.').next().unwrap_or(value);
    let is_mode = ["ft", "filetype", "syn", "syntax"].contains(&name);
    Some(value).filter(|value| is_mode && !value.is_empty())
}

#[cfg(test)]
mod tests;
