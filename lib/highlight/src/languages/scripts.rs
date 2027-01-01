//! Languages that run programs.

use super::parts::{
    CALL, CURLY, DOUBLED_QUOTE, ESCAPE, HASH_COMMENT, HYPHENATED, LONG_QUOTES, NUMBER, QUOTED_TEXT,
    QUOTES, ROUND, TEXT, TRIPLE_TEXT,
};
use crate::language::{Class, Language, Rule};

pub(super) const AUTOHOTKEY: Language = Language {
    name: "AutoHotkey",
    files: "ahk ahk1 ahk2 ahkl",
    ignores_case: true,
    rules: &[
        Rule::Groups(&[Class::Comment], r"(?:^|\s)(;.*)"),
        Rule::region(Class::Comment, [r"^\s*/\*", r"\*/"], &[]),
        Rule::region(Class::Text, QUOTES, &[BACKTICK_ESCAPE, DOUBLED_QUOTE]),
        Rule::region(Class::Text, ["'", "'|\n"], &[BACKTICK_ESCAPE]),
        Rule::Groups(
            &[Class::Function, Class::Text],
            r"^\s*(:[^:\n]*:[^:\n]+)::(.*)",
        ),
        Rule::Match(Class::Function, r"^\s*[^\s;:][^;:\n]*(?=::)"),
        Rule::Match(Class::Keyword, r"^\s*#[a-z]\w*"),
        Rule::Match(Class::Variable, r"%\w+%|\ba_\w+"),
        Rule::Words(
            Class::Keyword,
            "and as break case catch class continue contains default else extends finally for \
             get global gosub goto if in is isset local loop new not or return set static \
             super switch this throw try until while",
        ),
        Rule::Words(Class::Constant, "true false unset"),
        CALL,
        NUMBER,
    ],
};

pub(super) const JUST: Language = Language {
    name: "just",
    files: "just justfile .justfile",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        Rule::region(Class::Text, ["'''", "'''"], &[]),
        TRIPLE_TEXT,
        Rule::region(Class::Text, ["```", "```"], &[]),
        TEXT,
        Rule::region(Class::Text, ["'", "'|\n"], &[]),
        Rule::region(Class::Text, ["`", "`|\n"], &[]),
        Rule::Match(Class::Attribute, r"^\[[^\]\n]*\]"),
        Rule::Groups(
            &[Class::Keyword, Class::Attribute],
            r"^(set|unset)\s+([\w-]+)",
        ),
        Rule::Groups(
            &[Class::Keyword, Class::Variable],
            r"^(?:(alias|export|unexport)\s+)?([A-Za-z_][\w-]*)\s*:=",
        ),
        Rule::Match(Class::Keyword, r"^(?:import|mod)\b"),
        Rule::headed(
            Class::Plain,
            [r"^@?([A-Za-z_][\w-]*)", "\n"],
            &[Class::Function],
            &[HASH_COMMENT, TEXT, QUOTED_TEXT, CALL, NUMBER],
        ),
        HYPHENATED,
        Rule::Words(
            Class::Keyword,
            "if else then elif fi for in do done while case esac",
        ),
        Rule::Words(Class::Constant, "true false"),
        Rule::Match(Class::Variable, r"\$\{?[\w@#?*!]+\}?"),
        CALL,
        NUMBER,
    ],
};

pub(super) const NUSHELL: Language = Language {
    name: "Nushell",
    files: "nu",
    ignores_case: false,
    rules: &[
        Rule::Groups(&[Class::Comment], r"(?:^|\s)(#.*)"),
        Rule::region(Class::Text, [r#"\$""#, r#"""#], &[ESCAPE, ROUND]),
        Rule::region(Class::Text, [r"\$'", "'"], &[ROUND]),
        Rule::region(Class::Text, ["r##'", "'##"], &[]),
        Rule::region(Class::Text, ["r#'", "'#"], &[]),
        Rule::region(Class::Text, LONG_QUOTES, &[ESCAPE]),
        Rule::region(Class::Text, ["'", "'"], &[]),
        Rule::region(Class::Text, ["`", "`"], &[]),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"\b(def|extern|alias|module)\s+([\w-]+)",
        ),
        Rule::Match(Class::Attribute, r"\B--?[A-Za-z][\w-]*"),
        Rule::Match(Class::Attribute, r"^\s*@[a-z][\w-]*"),
        Rule::Match(Class::Variable, r"\$[A-Za-z_][\w-]*"),
        Rule::Words(
            Class::Keyword,
            "def-env export-env hide-env let-env source-env def extern export module use \
             overlay hide source alias let mut const if else match for while loop break \
             continue return try catch finally do error and or xor not in not-in has not-has \
             like not-like starts-with ends-with bit-and bit-or bit-xor bit-shl bit-shr mod",
        ),
        Rule::Words(
            Class::Type,
            "cell-path int string bool list record table nothing any path closure duration \
             datetime filesize float binary glob range number oneof",
        ),
        Rule::Words(
            Class::Function,
            "group-by is-empty is-not-empty is-terminal is-admin load-env par-each run-external \
             sort-by split-by str-join uniq-by with-env with-capacity append cd char chunks \
             collect columns compact complete cp date debug decode default describe detect drop \
             du each encode enumerate every exec exit explore fill filter first flatten format \
             from generate get hash headers help histogram history http input insert inspect \
             interleave into items job join last length lines ls math merge metadata mkdir \
             mktemp move mv open parse plugin prepend print ps query random reduce reject \
             rename reverse rm roll rotate save scope select seq shuffle skip sleep slice sort \
             split start stor str sys take tee term timeit to touch transpose tutor uniq \
             update upsert url values version view watch where which whoami window wrap zip",
        ),
        HYPHENATED,
        Rule::Words(Class::Constant, "true false null"),
        NUMBER,
    ],
};

/// A backtick and the character that it gives another meaning.
const BACKTICK_ESCAPE: Rule = Rule::Match(Class::Escape, "`.");
const POWERSHELL_VARIABLE: Rule = Rule::Match(Class::Variable, r"\$(?:\{[^}\n]*\}|\w[\w:]*|[$?^])");
const POWERSHELL_TEXT: &[Rule] = &[
    BACKTICK_ESCAPE,
    DOUBLED_QUOTE,
    Rule::region(Class::Plain, [r"\$\(", r"\)"], &[ROUND, Rule::Language]),
    POWERSHELL_VARIABLE,
];

pub(super) const POWERSHELL: Language = Language {
    name: "PowerShell",
    files: "ps1 psm1 psd1 psrc pssc",
    ignores_case: true,
    rules: &[
        Rule::region(Class::Comment, ["<#", "#>"], &[]),
        HASH_COMMENT,
        Rule::region(Class::Text, [r#"@""#, r#"^"@"#], POWERSHELL_TEXT),
        Rule::region(Class::Text, ["@'", "^'@"], &[]),
        Rule::region(Class::Text, LONG_QUOTES, POWERSHELL_TEXT),
        Rule::region(Class::Text, ["'", "'"], &[Rule::Match(Class::Escape, "''")]),
        Rule::Match(Class::Plain, "`."),
        Rule::Match(Class::Constant, r"\$(?:true|false|null)\b"),
        POWERSHELL_VARIABLE,
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"\b(function|filter|workflow|configuration)\s+([\w:-]+)",
        ),
        Rule::Match(
            Class::Keyword,
            r"-[ci]?(?:eq|ne|gt|ge|lt|le|like|notlike|match|notmatch|contains|notcontains|in|notin|replace|split)\b|-(?:and|or|xor|not|band|bor|bxor|bnot|shl|shr|is|isnot|as|join|f)\b",
        ),
        Rule::Match(Class::Attribute, r"\B-[a-z]\w*"),
        Rule::Groups(&[Class::Type], r"\[([a-z][\w.]*)"),
        Rule::Match(Class::Function, r"\b[a-z]\w*-[a-z]\w*"),
        Rule::Words(
            Class::Keyword,
            "begin break catch class clean continue data do dynamicparam else elseif end enum \
             exit finally for foreach from hidden if in inlinescript parallel param process \
             return sequence static switch throw trap try until using while",
        ),
        NUMBER,
    ],
};

pub(super) const RAKU: Language = Language {
    name: "Raku",
    files: "raku rakumod rakudoc rakutest p6 pl6 pm6 t6 nqp",
    ignores_case: false,
    rules: &[
        Rule::region(Class::Comment, [r"^=begin\b", r"^=end\b.*"], &[]),
        Rule::Match(Class::Comment, r"^=[a-z]\w*.*"),
        Rule::region(Class::Comment, [r"#[`|=]\(", r"\)"], &[]),
        HASH_COMMENT,
        Rule::region(Class::Text, LONG_QUOTES, &[ESCAPE, CURLY, RAKU_VARIABLE]),
        Rule::Groups(&[Class::Text], r"(?:^|[^\w])('(?:[^'\\\n]|\\.)*')"),
        Rule::Match(Class::Text, "«[^»\n]*»"),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"\b(sub|method|submethod|multi|macro|token|rule|regex|proto)\s+([\w-]+)",
        ),
        RAKU_VARIABLE,
        HYPHENATED,
        Rule::Words(
            Class::Keyword,
            "sub method submethod multi macro token rule regex proto class role grammar module \
             package enum subset my our has state constant let temp unit use need require no \
             import is does of returns where if elsif else unless with orwith without given \
             when default for loop while until repeat last next redo return fail die try CATCH \
             CONTROL BEGIN CHECK INIT END ENTER LEAVE KEEP UNDO FIRST NEXT LAST PRE POST gather \
             take do start react supply whenever emit done and or not xor eq ne lt le gt ge cmp \
             leg div mod x xx so self",
        ),
        Rule::Words(Class::Constant, "pi tau"),
        Rule::Match(Class::Type, r"\b[A-Z]\w*(?:::\w+)*"),
        CALL,
        NUMBER,
    ],
};

const RAKU_VARIABLE: Rule = Rule::Match(Class::Variable, r"[$@%&][*!.?^:<=~]?[A-Za-z_][\w-]*");
