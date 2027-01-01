//! Notations for values, and files whose tools read nothing else.

use super::parts::{
    C_COMMENT, CAPITALISED, ESCAPE, HASH_COMMENT, LABEL, LONG_TEXT, NESTED_COMMENT, NUMBER, QUOTES,
    TEXT, TRIPLE_TEXT,
};
use crate::language::{Class, Language, Rule};

pub(super) const BUNDLER_LOCK: Language = Language {
    name: "Bundler Lockfile",
    files: "Gemfile.lock gems.locked",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Keyword, r"^[A-Z][A-Z ]*$|^[A-Z][A-Z ]*\n"),
        Rule::Groups(&[Class::Attribute, Class::Text], r"^  (\w+):\s*(.*)"),
        Rule::Match(Class::Number, r"\b[0-9]+(?:\.[0-9A-Za-z]+)+(?:-[\w.-]+)?"),
    ],
};

pub(super) const CODEOWNERS: Language = Language {
    name: "Code Owners",
    files: "CODEOWNERS",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::Match(Class::Keyword, r"^\^?\[[^\]\n]*\](?:\[[0-9]+\])?"),
        Rule::Match(Class::Variable, r"\B@[\w./-]+|\b[\w.+-]+@[\w.-]+"),
        Rule::Match(Class::Escape, r"\\.|[*?]"),
    ],
};

pub(super) const GETTEXT: Language = Language {
    name: "Gettext",
    files: "po pot",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Attribute, "^#,.*"),
        HASH_COMMENT,
        Rule::region(
            Class::Text,
            QUOTES,
            &[
                ESCAPE,
                Rule::Match(
                    Class::Variable,
                    r"%(?:[0-9]+\$)?[-+#0']*(?:[0-9]+|\*)?(?:\.(?:[0-9]+|\*))?(?:hh|h|ll|l|j|z|t|L)?[diouxXeEfFgGaAcCsSpnm%]|%\(\w+\)[a-z]|\{\w*\}",
                ),
            ],
        ),
        Rule::Words(Class::Keyword, "msgctxt msgid_plural msgid msgstr domain"),
        NUMBER,
    ],
};

pub(super) const JSON5: Language = Language {
    name: "JSON5",
    files: "json5 hjson",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        HASH_COMMENT,
        Rule::Groups(
            &[Class::Attribute],
            r#"("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|[A-Za-z_$][\w$-]*)\s*:"#,
        ),
        Rule::region(Class::Text, ["'''", "'''"], &[]),
        LONG_TEXT,
        Rule::region(Class::Text, ["'", "'"], &[ESCAPE]),
        Rule::Words(Class::Constant, "true false null Infinity NaN"),
        NUMBER,
    ],
};

pub(super) const KDL: Language = Language {
    name: "KDL",
    files: "kdl",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::Match(Class::Comment, "/-"),
        Rule::region(Class::Text, [r#"r?##""#, r###""##"###], &[]),
        Rule::region(Class::Text, [r#"r?#""#, r##""#"##], &[]),
        TRIPLE_TEXT,
        LONG_TEXT,
        Rule::Match(Class::Constant, r"#(?:true|false|null|inf|-inf|nan)\b"),
        Rule::Groups(&[Class::Type], r"\(([\w.-]+)\)"),
        Rule::Groups(&[Class::Attribute], r#"([^\s"(){}=;/\\#]+)="#),
        Rule::Groups(
            &[Class::Tag],
            r#"(?:^|[;{}])\s*([^\s"(){}=;/\\#0-9+-][^\s"(){}=;]*)"#,
        ),
        Rule::Words(Class::Constant, "true false null"),
        NUMBER,
    ],
};

pub(super) const RON: Language = Language {
    name: "RON",
    files: "ron",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::Groups(&[Class::Attribute], r"(#!\[[^\]\n]*\])"),
        Rule::region(Class::Text, [r#"b?r##""#, r###""##"###], &[]),
        Rule::region(Class::Text, [r#"b?r#""#, r##""#"##], &[]),
        Rule::region(Class::Text, [r#"b?r""#, r#"""#], &[]),
        Rule::region(Class::Text, [r#"b?""#, r#"""#], &[ESCAPE]),
        Rule::Match(Class::Text, r"b?'(?:[^'\\\n]|\\[^\n'][^'\n]*|\\')'"),
        Rule::Words(Class::Constant, "true false inf NaN None Some"),
        LABEL,
        CAPITALISED,
        NUMBER,
    ],
};

pub(super) const SOLUTION: Language = Language {
    name: "Visual Studio Solution",
    files: "sln",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::Match(Class::Number, r"\{[0-9A-Fa-f-]{36}\}"),
        Rule::region(
            Class::Text,
            QUOTES,
            &[Rule::Match(Class::Number, r"\{[0-9A-Fa-f-]{36}\}")],
        ),
        Rule::Words(
            Class::Keyword,
            "Project EndProject ProjectSection EndProjectSection Global EndGlobal \
             GlobalSection EndGlobalSection",
        ),
        Rule::Words(
            Class::Constant,
            "preProject postProject preSolution postSolution TRUE FALSE",
        ),
        NUMBER,
    ],
};

pub(super) const YARN_LOCK: Language = Language {
    name: "Yarn Lockfile",
    files: "yarn.lock",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::Match(Class::Tag, r"^\S[^\n]*:$|^\S[^\n]*:\n"),
        Rule::Groups(
            &[Class::Keyword],
            r"^ +(version|resolved|integrity|resolution|checksum|conditions|languageName|linkType|cacheKey|bin|dependencies|optionalDependencies|peerDependencies|dependenciesMeta|peerDependenciesMeta)\b",
        ),
        TEXT,
        Rule::Words(Class::Constant, "true false"),
        Rule::Match(Class::Number, r"[~^>=<]{0,2}\b[0-9]+(?:\.[0-9]+)+[\w.+-]*"),
    ],
};
