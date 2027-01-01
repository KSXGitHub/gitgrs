//! Every file in `samples` is in one of the languages and has marks around the parts that are
//! not plain text: `⟦Kif⟧` is an `if` in the colour of a keyword. [`MARKS`] has the letters.

use super::{Class, Language, Rule};
use crate::{
    Colour, Line, Scheme, Source, highlight, highlight::LONGEST_LINE, languages::ALL,
    syntax::Syntax,
};
use fancy_regex::RegexBuilder;
use gitgrs_worker::Cancel;
use pretty_assertions::{assert_eq, assert_ne};
use std::{
    collections::BTreeSet,
    fs, iter,
    path::Path,
    time::{Duration, Instant},
};
use syntect::{
    highlighting::Highlighter,
    parsing::{Regex, syntax_definition::Pattern},
};

/// The letters of the classes. Those that share a letter look the same in both schemes.
const MARKS: [(char, &[Class]); 9] = [
    ('A', &[Class::Attribute]),
    ('C', &[Class::Comment]),
    ('E', &[Class::Escape]),
    ('F', &[Class::Function]),
    ('K', &[Class::Keyword]),
    ('N', &[Class::Number, Class::Constant, Class::Type]),
    ('S', &[Class::Text]),
    ('T', &[Class::Tag]),
    ('V', &[Class::Variable]),
];

/// The schemes that the preferences start with.
fn schemes() -> [Scheme; 2] {
    ["GitHub", "OneHalfDark"].map(|name| Scheme::named(name).expect("it exists"))
}

fn colours_of(class: Class) -> [Colour; 2] {
    schemes().map(|scheme| {
        let highlighter = Highlighter::new(scheme.theme());
        let scopes = class.scopes().expect("they are valid");
        highlighter.style_for_stack(&scopes).foreground.into()
    })
}

/// The letter for the colours that a part has in each scheme, unless it is plain.
fn letter_of(colours: [Colour; 2]) -> Option<char> {
    if colours == colours_of(Class::Plain) {
        return None;
    }
    let marked = MARKS
        .iter()
        .find(|(_, classes)| classes.iter().any(|class| colours_of(*class) == colours));
    let (letter, _) = marked.unwrap_or_else(|| panic!("no class has the colours {colours:?}"));
    Some(*letter)
}

fn source<'text>(name: &'text str, text: &'text str) -> Source<'text> {
    Source {
        path: Path::new(name),
        first_line: text.lines().next().unwrap_or_default(),
    }
}

fn highlighted(name: &str, text: &str, scheme: Scheme) -> Vec<Line> {
    let mut lines = Vec::new();
    let source = source(name, text);
    highlight(source, text.lines(), scheme, &Cancel::default(), |batch| {
        lines.extend(batch)
    });
    lines
}

fn colours(line: &Line) -> impl Iterator<Item = Colour> {
    line.iter()
        .flat_map(|span| iter::repeat_n(span.colour, span.length as usize))
}

/// The text with its marks.
fn marked(name: &str, text: &str) -> String {
    let [light, dark] = schemes().map(|scheme| highlighted(name, text, scheme));
    let mut marked = String::new();
    for (line, (light, dark)) in text.lines().zip(light.iter().zip(&dark)) {
        let colours: Vec<_> = colours(light).zip(colours(dark)).collect();
        let mut rest = line;
        for part in colours.chunk_by(|one, other| one == other) {
            let split = rest.split_at_checked(part.len());
            let (part_text, after) = split.expect("whole characters");
            rest = after;
            let (light, dark) = part[0];
            let words = part_text.trim();
            match letter_of([light, dark]).filter(|_| !words.is_empty()) {
                Some(letter) => {
                    marked += &part_text.replace(words, &format!("⟦{letter}{words}⟧"));
                }
                None => marked += part_text,
            }
        }
        marked += rest;
        marked.push('\n');
    }
    marked
}

fn without_marks(marked: &str) -> String {
    let mut parts = marked.split('⟦');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text += part.get(1..).expect("a letter follows the mark");
    }
    text.replace('⟧', "")
}

/// The names of the samples and their marked texts.
fn samples() -> Vec<(String, String)> {
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/samples");
    let entries = fs::read_dir(directory).expect("it exists");
    let samples = entries.map(|entry| {
        let path = entry.expect("it can be read").path();
        let name = path.file_stem().expect("it has a name");
        let name = name.to_str().expect("it is UTF-8").to_owned();
        (name, fs::read_to_string(path).expect("it can be read"))
    });
    samples.collect()
}

fn collect_classes(rules: &[Rule], classes: &mut Vec<Class>) {
    for rule in rules {
        match rule {
            Rule::Words(class, _) | Rule::Match(class, _) => classes.push(*class),
            Rule::Groups(groups, _) => classes.extend(*groups),
            Rule::Region(region) => {
                classes.push(region.class);
                classes.extend(region.heads);
                collect_classes(region.inside, classes);
            }
            Rule::All(rules) => collect_classes(rules, classes),
            Rule::Language | Rule::Itself => {}
        }
    }
}

/// The letters that a sample of the language has to have.
fn letters_of(language: &Language) -> BTreeSet<char> {
    let mut classes = Vec::new();
    collect_classes(language.rules, &mut classes);
    let letters = MARKS
        .iter()
        .filter(|(_, marked)| marked.iter().any(|class| classes.contains(class)));
    letters.map(|(letter, _)| *letter).collect()
}

#[test]
fn the_samples_have_the_colours_they_are_marked_with() {
    for (name, sample) in samples() {
        assert_eq!(marked(&name, &without_marks(&sample)), sample, "{name}");
    }
}

#[test]
fn the_samples_show_every_colour_of_every_language() {
    let samples = samples();
    let missing = ALL.iter().enumerate().map(|(index, language)| {
        let samples = samples.iter().filter(|(name, sample)| {
            let text = without_marks(sample);
            let syntax = Syntax::of(&source(name, &text));
            matches!(syntax, Some(Syntax::Described(found)) if found == index)
        });
        let pairs =
            samples.flat_map(|(_, sample)| iter::zip(sample.chars(), sample.chars().skip(1)));
        let marks = pairs.filter(|(mark, _)| *mark == '⟦');
        let shown: BTreeSet<_> = marks.map(|(_, letter)| letter).collect();
        let missing: String = letters_of(language).difference(&shown).collect();
        (language.name, missing)
    });
    let missing: Vec<_> = missing.filter(|(_, letters)| !letters.is_empty()).collect();
    assert_eq!(missing, []);
}

#[test]
fn the_default_schemes_tell_the_classes_apart() {
    for (_, classes) in MARKS {
        for class in classes {
            let plain = colours_of(Class::Plain);
            let pairs = iter::zip(colours_of(*class), plain);
            pairs.for_each(|(colour, plain)| assert_ne!(colour, plain, "{class:?}"));
        }
    }
    let main = [Class::Comment, Class::Keyword, Class::Text, Class::Number];
    for (index, class) in main.iter().enumerate() {
        for other in &main[index + 1..] {
            let pairs = iter::zip(colours_of(*class), colours_of(*other));
            pairs.for_each(|(colour, of_other)| {
                assert_ne!(colour, of_other, "{class:?} and {other:?}");
            });
        }
    }
}

/// The patterns of a language, as `syntect` gets them.
fn patterns(language: &Language) -> Vec<String> {
    let set = language.syntax_set().expect(language.name);
    let set = set.into_builder();
    let contexts = set.syntaxes()[0].contexts.values();
    let patterns = contexts.flat_map(|context| &context.patterns);
    let patterns = patterns.filter_map(|pattern| match pattern {
        Pattern::Match(pattern) => Some(pattern.regex().regex_str().to_owned()),
        Pattern::Include(_) => None,
    });
    patterns.collect()
}

/// Lines as long as the longest that is looked at, each of one part that repeats itself.
fn hostile_lines() -> Vec<String> {
    let parts = r#"
        a a- a. a: a= a( a/ A A_ 0 0. é ( [ { {{ ${ $( \( < <a << " ' ` """ \ "\( "${ / /* (* (;
        # #{ % %{ @ - -- -> = : , * + ~ ^ $ ?
    "#;
    let parts = parts.split_whitespace();
    let parts = parts.chain([" ", "\t", "a ", "0 ", "<a ", "( "]);
    parts
        .map(|part| part.repeat(LONGEST_LINE / part.len()))
        .collect()
}

/// `syntect` compiles a pattern when a file first needs it, and panics where it cannot.
#[test]
fn every_pattern_is_a_regular_expression() {
    for language in ALL {
        for pattern in patterns(language) {
            let error = Regex::try_compile(&pattern);
            assert!(error.is_none(), "{}: {pattern}: {error:?}", language.name);
        }
    }
}

/// The engine gives up on a search that goes back too often, and `syntect` takes that for a
/// pattern that does not match.
#[test]
fn no_pattern_goes_back_without_bound() {
    let patterns: BTreeSet<_> = ALL.iter().flat_map(patterns).collect();
    let lines = hostile_lines();
    for pattern in patterns {
        let mut regex = RegexBuilder::new(&pattern);
        let regex = regex.oniguruma_mode(true).build().expect(&pattern);
        for line in &lines {
            let error = regex.find_iter(line).find_map(Result::err);
            let start: String = line.chars().take(8).collect();
            assert!(error.is_none(), "{pattern} in {start:?}: {error:?}");
        }
    }
}

/// A file that nobody wrote by hand must not hold up the worker.
#[test]
fn a_line_that_repeats_itself_is_soon_done() {
    let lines = hostile_lines();
    for language in ALL {
        let started = Instant::now();
        let name = language.files.split_whitespace().next().unwrap_or_default();
        let name = format!("a.{name}");
        for line in &lines {
            assert_eq!(highlighted(&name, line, schemes()[0]).len(), 1);
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(20),
            "{}: {elapsed:?}",
            language.name,
        );
    }
}
