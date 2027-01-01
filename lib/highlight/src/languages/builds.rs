//! Languages that configure and build programs.

use super::parts::{
    C_COMMENT, CALL, ESCAPE, HASH_COMMENT, HYPHENATED, LABEL, NUMBER, QUOTED_TEXT, QUOTES, TEXT,
};
use crate::language::{Class, Language, Rule};

pub(super) const BICEP: Language = Language {
    name: "Bicep",
    files: "bicep bicepparam",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        Rule::region(Class::Text, ["'''", "'''"], &[]),
        Rule::region(
            Class::Text,
            ["'", "'|\n"],
            &[
                ESCAPE,
                Rule::region(Class::Plain, [r"\$\{", r"\}"], &[Rule::Language]),
            ],
        ),
        Rule::Match(Class::Attribute, r"^\s*@[\w.]+"),
        Rule::Groups(
            &[Class::Keyword, Class::Variable],
            r"^\s*(param|var|output|resource|module|func|type)\s+(\w+)",
        ),
        Rule::Match(
            Class::Keyword,
            r"^\s*(?:targetScope|metadata|extension|import|using|assert)\b",
        ),
        Rule::Groups(&[Class::Keyword], r"\b(for|if)\s*\(?"),
        LABEL,
        Rule::Words(Class::Keyword, "existing in as from with"),
        Rule::Words(Class::Type, "string int bool object array"),
        Rule::Words(Class::Constant, "true false null"),
        CALL,
        NUMBER,
    ],
};

pub(super) const KCONFIG: Language = Language {
    name: "Kconfig",
    files: "Kconfig Config.in",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::headed(
            Class::Comment,
            // Less indentation ends the text. In practice the next entry has none at all.
            [r"^\s+(help|---help---)\s*\n", r"^(?=\S)"],
            &[Class::Keyword],
            &[],
        ),
        TEXT,
        QUOTED_TEXT,
        Rule::region(Class::Variable, [r"\$\(", r"\)|\n"], &[Rule::Itself]),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"^\s*(config|menuconfig|choice)\s+(\w+)",
        ),
        Rule::Words(
            Class::Type,
            "bool tristate string hex int def_bool def_tristate",
        ),
        Rule::Words(
            Class::Keyword,
            "config menuconfig choice endchoice comment menu endmenu if endif source osource \
             rsource orsource mainmenu prompt default depends on select imply visible range \
             option modules optional transitional",
        ),
        Rule::Words(Class::Constant, "y m n"),
        // The name of an option may start with a digit.
        Rule::Match(Class::Number, r"\b(?:0x[0-9a-fA-F]+|[0-9]+)\b"),
    ],
};

pub(super) const M4: Language = Language {
    name: "M4",
    files: "m4 ac configure.in",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"\bdnl\b.*"),
        Rule::Groups(&[Class::Comment], r"(?:^|\s)(#.*)"),
        TEXT,
        Rule::Groups(&[Class::Text], r"(?:^|[\s\[(=,])('[^'\n]*')"),
        Rule::Match(
            Class::Function,
            r"\b[A-Za-z][A-Za-z0-9]*_[A-Z][A-Z0-9_]*\b|\bm4_\w+",
        ),
        Rule::Words(
            Class::Function,
            "define undefine defn pushdef popdef ifdef ifelse shift changequote changecom \
             divert undivert include sinclude index regexp substr translit format incr decr \
             eval esyscmd syscmd errprint dumpdef",
        ),
        Rule::Words(
            Class::Keyword,
            "if then elif else fi for in do done while until case esac test",
        ),
        Rule::Match(Class::Variable, r"\$\{?[\w@*#?]+\}?"),
        Rule::Words(Class::Constant, "yes no true false"),
        NUMBER,
    ],
};

pub(super) const MESON: Language = Language {
    name: "Meson",
    files: "meson.build meson.options meson_options.txt",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::region(Class::Text, ["f?'''", "'''"], &[MESON_VARIABLE]),
        Rule::region(Class::Text, ["f?'", "'|\n"], &[ESCAPE, MESON_VARIABLE]),
        Rule::Words(
            Class::Keyword,
            "if elif else endif foreach endforeach break continue and or not in",
        ),
        Rule::Words(Class::Constant, "true false"),
        Rule::Words(
            Class::Variable,
            "meson build_machine host_machine target_machine",
        ),
        LABEL,
        CALL,
        NUMBER,
    ],
};

const MESON_VARIABLE: Rule = Rule::Match(Class::Variable, r"@\w+@");

pub(super) const QMAKE: Language = Language {
    name: "QMake",
    files: "pro pri prf",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::Match(
            Class::Variable,
            r"\$\$(?:\{[^}\n]*\}|\([^)\n]*\)|\[[^\]\n]*\]|[\w.]+)",
        ),
        Rule::region(
            Class::Text,
            QUOTES,
            &[ESCAPE, Rule::Match(Class::Variable, r"\$\$[\w.]+")],
        ),
        Rule::Groups(&[Class::Attribute], r"\b([A-Za-z_][\w.]*)\s*[-+*~]?="),
        Rule::Words(
            Class::Keyword,
            "else for in return defineTest defineReplace",
        ),
        Rule::Words(Class::Constant, "true false"),
        CALL,
        HYPHENATED,
        NUMBER,
    ],
};

pub(super) const RPM_SPEC: Language = Language {
    name: "RPM Spec",
    files: "spec",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"^\s*#.*"),
        Rule::Match(
            Class::Keyword,
            r"^%(?:prep|build|install|check|clean|files|changelog|description|package|conf|generate_buildrequires|preun|postun|pretrans|posttrans|preuntrans|postuntrans|pre|post|trigger\w*|filetrigger\w*|transfiletrigger\w*|verifyscript|sourcelist|patchlist)\b",
        ),
        Rule::Match(
            Class::Keyword,
            r"%(?:if|ifarch|ifnarch|ifos|ifnos|elif|elifarch|elifos|else|endif|global|define|undefine|bcond_with|bcond_without|bcond|include)\b",
        ),
        RPM_MACRO,
        Rule::Groups(&[Class::Attribute], r"^([A-Za-z]\w*(?:\([^)\n]*\))?):"),
        Rule::Match(Class::Function, r"^\* .*"),
        Rule::region(Class::Text, QUOTES, &[ESCAPE, RPM_MACRO]),
        Rule::Groups(&[Class::Text], r"(?:^|[\s=(])('[^'\n]*')"),
        HYPHENATED,
        // The words are common in a description, so only where a command starts.
        Rule::Groups(
            &[Class::Keyword],
            r"(?:^|[;&|])\s*(if|then|elif|else|fi|for|do|done|while|until|case|esac)\b",
        ),
        Rule::Match(Class::Variable, r"\$\{?[\w@*#?]+\}?"),
        NUMBER,
    ],
};

const RPM_MACRO: Rule = Rule::Match(Class::Variable, r"%(?:\{[^}\n]*\}|[?!]*\w+|%)");
