//! Templates for web pages.

use super::parts::{C_COMMENT, ESCAPE, LONG_QUOTES, NUMBER, QUOTED_TEXT, TEXT};
use crate::language::{Class, Language, Rule};

pub(super) const GO_TEMPLATE: Language = Language {
    name: "Go Template",
    files: "tmpl gotmpl gohtml gotxt tpl",
    ignores_case: false,
    rules: &[
        GO_ACTION,
        Rule::region(Class::Comment, ["<!--", "-->"], &[GO_ACTION]),
        Rule::headed(
            Class::Plain,
            [r"</?([A-Za-z][\w:.-]*)", "/?>"],
            &[Class::Tag],
            &[
                GO_ACTION,
                Rule::region(Class::Text, LONG_QUOTES, &[GO_ACTION]),
                Rule::region(Class::Text, ["'", "'"], &[GO_ACTION]),
                TAG_ATTRIBUTE,
            ],
        ),
    ],
};

const GO_ACTION: Rule = Rule::All(&[
    Rule::region(Class::Comment, [r"\{\{-?\s*/\*", r"\*/\s*-?\}\}"], &[]),
    Rule::region(
        Class::Plain,
        [r"\{\{-?", r"-?\}\}"],
        &[
            TEXT,
            Rule::region(Class::Text, ["`", "`"], &[]),
            Rule::Match(Class::Variable, r"\$\w*|\.[A-Za-z_]\w*"),
            Rule::Words(
                Class::Keyword,
                "if else end range with define template block break continue include",
            ),
            Rule::Words(Class::Constant, "true false nil"),
            NUMBER,
            Rule::Match(Class::Function, r"\b[A-Za-z_]\w*"),
        ],
    ),
]);

pub(super) const HANDLEBARS: Language = Language {
    name: "Handlebars",
    files: "hbs handlebars mustache",
    ignores_case: false,
    rules: &[
        MUSTACHE,
        Rule::region(Class::Comment, ["<!--", "-->"], &[MUSTACHE]),
        Rule::headed(
            Class::Plain,
            [r"</?([A-Za-z][\w:.-]*)", "/?>"],
            &[Class::Tag],
            &[
                MUSTACHE,
                Rule::region(Class::Text, LONG_QUOTES, &[MUSTACHE]),
                Rule::region(Class::Text, ["'", "'"], &[MUSTACHE]),
                TAG_ATTRIBUTE,
            ],
        ),
    ],
};

const MUSTACHE: Rule = Rule::All(&[
    Rule::region(Class::Comment, [r"\{\{~?!--", r"--~?\}\}"], &[]),
    Rule::region(Class::Comment, [r"\{\{~?!", r"\}\}"], &[]),
    Rule::headed(
        Class::Plain,
        [
            r"\{\{\{?~?(?:([#/^]>?\*?\s*[\w./-]+)|(else)\b|([>&]))?",
            r"~?\}?\}\}",
        ],
        &[Class::Keyword, Class::Keyword, Class::Keyword],
        &[
            TEXT,
            QUOTED_TEXT,
            Rule::Groups(&[Class::Attribute], r"\b([A-Za-z_][\w-]*)="),
            Rule::Words(Class::Keyword, "as if unless each with this"),
            Rule::Words(Class::Constant, "true false null undefined"),
            NUMBER,
            Rule::Match(Class::Variable, r"@?[A-Za-z_][\w.-]*"),
        ],
    ),
]);

const TAG_ATTRIBUTE: Rule = Rule::Match(Class::Attribute, r"[A-Za-z_:@*][\w:.@-]*");

pub(super) const PUG: Language = Language {
    name: "Pug",
    files: "pug jade",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"^\s*//.*"),
        Rule::headed(
            Class::Plain,
            [r"^\s*(-|!?=)", "\n"],
            &[Class::Keyword],
            &[PUG_CODE],
        ),
        Rule::headed(
            Class::Plain,
            [
                r"^\s*(if|else|unless|each|for|while|case|when|default)\b",
                "\n",
            ],
            &[Class::Keyword],
            &[PUG_CODE],
        ),
        Rule::Match(
            Class::Keyword,
            r"^\s*(?:doctype|include|extends|block|append|prepend|mixin|yield)\b",
        ),
        Rule::headed(
            Class::Plain,
            [r"^\s*(\+[\w-]+)\(", r"\)"],
            &[Class::Function],
            &[PUG_ROUND, PUG_CODE],
        ),
        Rule::Match(Class::Function, r"^\s*\+[\w-]+"),
        Rule::Match(Class::Keyword, r"^\s*:[\w-]+"),
        Rule::headed(
            Class::Plain,
            [r"^\s*([A-Za-z][\w:-]*)?((?:[.#][A-Za-z_][\w-]*)*)\(", r"\)"],
            &[Class::Tag, Class::Attribute],
            &[
                Rule::Groups(&[Class::Attribute], r"([\w:@.-]+)\s*!?="),
                PUG_ROUND,
                PUG_CODE,
            ],
        ),
        Rule::Groups(
            &[Class::Tag, Class::Attribute],
            r"^\s*([A-Za-z][\w:-]*)?((?:[.#][A-Za-z_][\w-]*)*)",
        ),
        Rule::region(Class::Plain, [r"[#!]\{", r"\}"], &[PUG_CURLY, PUG_CODE]),
    ],
};

/// Code in round brackets inside of a region of code.
const PUG_ROUND: Rule = Rule::region(Class::Plain, [r"\(", r"\)"], &[Rule::Itself, PUG_CODE]);
/// Code in curly brackets inside of a region of code.
const PUG_CURLY: Rule = Rule::region(Class::Plain, [r"\{", r"\}"], &[Rule::Itself, PUG_CODE]);
/// The part of JavaScript that templates use.
const PUG_CODE: Rule = Rule::All(&[
    C_COMMENT,
    TEXT,
    QUOTED_TEXT,
    Rule::region(Class::Text, ["`", "`"], &[ESCAPE]),
    Rule::Words(
        Class::Keyword,
        "const else for function if in let new of return typeof var while",
    ),
    Rule::Words(Class::Constant, "true false null undefined"),
    NUMBER,
]);
