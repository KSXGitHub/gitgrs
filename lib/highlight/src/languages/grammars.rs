//! Languages that describe languages.

use super::parts::{C_COMMENT, ESCAPE, NESTED_COMMENT, NUMBER, QUOTED_TEXT, QUOTES};
use crate::language::{Class, Language, Rule};

/// A text in which a backslash stands for itself.
const PLAIN_TEXT: Rule = Rule::All(&[
    Rule::region(Class::Text, QUOTES, &[]),
    Rule::region(Class::Text, ["'", "'|\n"], &[]),
]);

pub(super) const ABNF: Language = Language {
    name: "ABNF",
    files: "abnf",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, ";.*"),
        Rule::region(Class::Text, [r#"(?:%[is])?""#, r#""|\n"#], &[]),
        Rule::Match(Class::Text, r"<[^>\n]*>"),
        Rule::Groups(&[Class::Function], r"^\s*([A-Za-z][\w-]*)\s*=/?"),
        Rule::Match(Class::Number, r"%[bdxBDX][0-9a-fA-F.-]+"),
        Rule::Match(
            Class::Constant,
            r"(?:ALPHA|BIT|CHAR|CRLF|CR|CTL|DIGIT|DQUOTE|HEXDIG|HTAB|LF|LWSP|OCTET|SP|VCHAR|WSP)\b",
        ),
        Rule::Match(Class::Plain, r"[A-Za-z][\w-]*"),
        Rule::Match(Class::Keyword, r"[0-9]*\*[0-9]*"),
        Rule::Match(Class::Number, "[0-9]+"),
    ],
};

pub(super) const ANTLR: Language = Language {
    name: "ANTLR",
    files: "g4 g3",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        QUOTED_TEXT,
        Rule::region(Class::Text, [r"\[", r"\]|\n"], &[ESCAPE]),
        Rule::Words(
            Class::Keyword,
            "grammar lexer parser options tokens channels import fragment mode returns locals \
             throws catch finally skip channel pushMode popMode more type",
        ),
        Rule::Match(Class::Attribute, r"#\s*\w+|^\s*@[\w:]+"),
        Rule::Match(Class::Constant, r"\b[A-Z][A-Z0-9_]*\b"),
        Rule::Match(Class::Function, r"^[A-Za-z_]\w*"),
        Rule::Match(Class::Keyword, r"[*+?|~]|->"),
        NUMBER,
    ],
};

pub(super) const EBNF: Language = Language {
    name: "EBNF",
    files: "ebnf bnf",
    ignores_case: false,
    rules: &[
        Rule::region(Class::Comment, [r"\(\*", r"\*\)"], &[Rule::Itself]),
        Rule::region(Class::Comment, [r"/\*", r"\*/"], &[]),
        PLAIN_TEXT,
        Rule::Match(Class::Escape, r"\?\s[^?\n]*\s\?"),
        Rule::Groups(
            &[Class::Function],
            r"^\s*(?:\[[0-9]+\]\s*)?(<[^>\n]+>|[A-Za-z][\w -]*?)\s*(?:::?)?=",
        ),
        Rule::Match(Class::Number, r"#x[0-9a-fA-F]+"),
        Rule::region(Class::Text, [r"\[(?:\^|[^\s\]]-)", r"\]|\n"], &[]),
        NUMBER,
        Rule::Match(Class::Keyword, r"[*+?|]"),
    ],
};

pub(super) const PEST: Language = Language {
    name: "Pest",
    files: "pest",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::region(Class::Text, [r#"\^?""#, r#""|\n"#], &[ESCAPE]),
        QUOTED_TEXT,
        Rule::Groups(&[Class::Function], r"^\s*([A-Za-z_]\w*)\s*="),
        Rule::Match(
            Class::Constant,
            r"\b(?:ANY|SOI|EOI|NEWLINE|WHITESPACE|COMMENT|ASCII|ASCII_\w+|PUSH|PUSH_LITERAL|PEEK|PEEK_ALL|POP|POP_ALL|DROP)\b",
        ),
        Rule::Match(Class::Keyword, r"[_@$!](?:\s*\{)|[*+?|~!&]"),
        NUMBER,
    ],
};
