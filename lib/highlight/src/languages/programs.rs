//! Languages for programs of any kind.

use super::parts::{
    C_COMMENT, CALL, CAPITALISED, CURLY, DOUBLED_QUOTE, ESCAPE, LABEL, LONG_TEXT, NESTED_COMMENT,
    NUMBER, QUOTES, ROUND, SLASH_COMMENT, TEXT,
};
use crate::language::{Class, Language, Rule};

pub(super) const GLEAM: Language = Language {
    name: "Gleam",
    files: "gleam",
    ignores_case: false,
    rules: &[
        SLASH_COMMENT,
        LONG_TEXT,
        Rule::Match(Class::Attribute, r"^\s*@[a-z]+"),
        Rule::Words(
            Class::Keyword,
            "as assert auto case const delegate derive echo else fn if implement import let \
             macro opaque panic pub test todo type use",
        ),
        LABEL,
        CAPITALISED,
        CALL,
        NUMBER,
    ],
};

pub(super) const HAXE: Language = Language {
    name: "Haxe",
    files: "hx hxml hscript",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        LONG_TEXT,
        Rule::region(
            Class::Text,
            ["'", "'"],
            &[
                ESCAPE,
                Rule::region(Class::Plain, [r"\$\{", r"\}"], &[CURLY, Rule::Language]),
                Rule::Match(Class::Variable, r"\$[A-Za-z_]\w*"),
            ],
        ),
        Rule::Match(Class::Text, r"~/(?:[^/\\\n]|\\.)+/[a-z]*"),
        Rule::Match(Class::Keyword, r"#(?:if|elseif|else|end|error)\b"),
        Rule::Match(Class::Attribute, r"@:?[A-Za-z_][\w.]*"),
        Rule::Words(
            Class::Keyword,
            "abstract break case cast catch class continue default do dynamic else enum \
             extends extern final for from function if implements import in inline interface \
             macro new operator overload override package private public return static super \
             switch this throw to try typedef untyped using var while",
        ),
        Rule::Words(Class::Constant, "true false null"),
        CAPITALISED,
        CALL,
        NUMBER,
    ],
};

pub(super) const PKL: Language = Language {
    name: "Pkl",
    files: "pkl pcf PklProject",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::region(Class::Text, [r#"#""""#, r##""""#"##], &[]),
        Rule::region(Class::Text, [r#"#""#, r##""#|\n"##], &[]),
        Rule::region(Class::Text, [r#"""""#, r#"""""#], PKL_TEXT),
        Rule::region(Class::Text, QUOTES, PKL_TEXT),
        Rule::region(Class::Text, ["`", "`|\n"], &[]),
        Rule::Match(Class::Attribute, r"^\s*@[A-Za-z_][\w.]*"),
        Rule::Words(
            Class::Keyword,
            "abstract amends as class const else extends external fixed for function hidden if \
             import in is let local module new open out outer read super this throw trace \
             typealias when",
        ),
        Rule::Words(Class::Constant, "true false null unknown nothing"),
        CAPITALISED,
        CALL,
        NUMBER,
    ],
};

const PKL_TEXT: &[Rule] = &[
    Rule::region(Class::Plain, [r"\\\(", r"\)"], &[ROUND, Rule::Language]),
    ESCAPE,
];

pub(super) const RESCRIPT: Language = Language {
    name: "ReScript",
    files: "res resi re rei",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        LONG_TEXT,
        Rule::region(
            Class::Text,
            ["`", "`"],
            &[
                ESCAPE,
                Rule::region(Class::Plain, [r"\$\{", r"\}"], &[CURLY, Rule::Language]),
            ],
        ),
        Rule::Match(Class::Text, r"'(?:[^'\\\n]|\\[^\n]+?)'"),
        Rule::Match(Class::Type, r"'[a-z_]\w*"),
        Rule::Match(
            Class::Attribute,
            r"%%?[a-z][\w.]*|@@?[a-z][\w.]*|~[a-z_]\w*",
        ),
        Rule::Match(Class::Constant, r"#[A-Za-z]\w*"),
        Rule::Words(
            Class::Keyword,
            "and as assert async await catch constraint downto else exception external for fun \
             if in include lazy let module mutable of open private pub rec sig struct switch to \
             try type unpack val when while with",
        ),
        Rule::Words(Class::Constant, "true false"),
        Rule::Words(
            Class::Type,
            "int float string bool char unit array list option promise dict bigint result",
        ),
        CAPITALISED,
        CALL,
        NUMBER,
    ],
};

pub(super) const SLINT: Language = Language {
    name: "Slint",
    files: "slint",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::region(
            Class::Text,
            QUOTES,
            &[
                Rule::region(Class::Plain, [r"\\\{", r"\}"], &[CURLY, Rule::Language]),
                ESCAPE,
            ],
        ),
        Rule::Match(Class::Number, r"#[0-9a-fA-F]{3,8}\b"),
        Rule::Match(Class::Function, r"@[a-z][\w-]*"),
        Rule::Match(Class::Keyword, r"\bin-out\b"),
        Rule::Groups(&[Class::Attribute], r"\b([A-Za-z_][\w-]*)\s*(?::|<=>)"),
        Rule::Match(
            Class::Function,
            r"(?<![\w-])[A-Za-z_][\w-]*(?=\s*(?:\([^)\n]*\)\s*)?=>)",
        ),
        Rule::Match(Class::Plain, r"\b[A-Za-z_]\w*(?:-\w+)+"),
        Rule::Words(
            Class::Keyword,
            "import from export component inherits struct enum global property in out private \
             callback function pure public protected animate states transitions when if for \
             else return root self parent",
        ),
        Rule::Words(Class::Constant, "true false"),
        Rule::Words(
            Class::Type,
            "angle bool brush color duration easing float image int length percent \
             physical-length relative-font-size string",
        ),
        CAPITALISED,
        CALL,
        Rule::Match(Class::Number, r"\b[0-9]+(?:\.[0-9]+)?(?:[a-z]+|%)?"),
    ],
};

pub(super) const VALA: Language = Language {
    name: "Vala",
    files: "vala vapi",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        Rule::region(Class::Text, [r#"""""#, r#"""""#], &[]),
        Rule::region(
            Class::Text,
            [r#"@""#, r#"""#],
            &[
                ESCAPE,
                Rule::region(Class::Plain, [r"\$\(", r"\)"], &[ROUND, Rule::Language]),
                Rule::Match(Class::Variable, r"\$[A-Za-z_]\w*"),
            ],
        ),
        TEXT,
        Rule::Match(Class::Text, r"'(?:[^'\\\n]|\\[^\n'][^'\n]{0,8}|\\')'"),
        Rule::Match(Class::Keyword, r"^\s*#(?:if|elif|else|endif)\b"),
        Rule::Groups(&[Class::Attribute], r"^\s*\[([A-Za-z]\w*)"),
        Rule::Words(
            Class::Keyword,
            "abstract as async base break case catch class const construct continue default \
             delegate delete do dynamic else ensures enum errordomain extern finally for \
             foreach get global if in inline interface internal is lock namespace new out \
             override owned params private protected public ref requires return sealed set \
             signal sizeof static struct switch this throw throws try typeof unlock unowned \
             using var virtual volatile weak while with yield",
        ),
        Rule::Words(
            Class::Type,
            "bool char double float int int8 int16 int32 int64 long short size_t ssize_t string \
             time_t uchar uint uint8 uint16 uint32 uint64 ulong unichar ushort va_list void",
        ),
        Rule::Words(Class::Constant, "true false null"),
        CALL,
        CAPITALISED,
        NUMBER,
    ],
};

pub(super) const VISUAL_BASIC: Language = Language {
    name: "Visual Basic",
    files: "vb vbs vba bas frm",
    ignores_case: true,
    rules: &[
        Rule::Match(Class::Comment, r"'.*|\brem\b.*"),
        Rule::region(
            Class::Text,
            [r#"\$""#, r#""c?|\n"#],
            &[
                DOUBLED_QUOTE,
                Rule::region(Class::Plain, [r"\{", r"\}"], &[Rule::Language]),
            ],
        ),
        Rule::region(Class::Text, [r#"""#, r#""c?|\n"#], &[DOUBLED_QUOTE]),
        Rule::Match(
            Class::Keyword,
            r"^\s*#(?:const|if|elseif|else|end (?:if|region)|region)\b",
        ),
        Rule::Match(
            Class::Number,
            r"#[0-9][0-9/: apm-]*#|&[hob][0-9a-f_]+[a-z&]*",
        ),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"\b(function|sub|property)\s+(\w+)",
        ),
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(class|module|structure|enum|interface|namespace)\s+([\w.]+)",
        ),
        Rule::Words(Class::Keyword, VISUAL_BASIC_KEYWORDS),
        Rule::Words(
            Class::Type,
            "boolean byte char currency date decimal double integer long object sbyte short \
             single string uinteger ulong ushort variant",
        ),
        Rule::Words(Class::Constant, "true false nothing null empty"),
        CALL,
        NUMBER,
    ],
};

const VISUAL_BASIC_KEYWORDS: &str = "addhandler addressof alias and andalso as async attribute await byref byval call case catch \
     cbool cbyte cchar cdate cdbl cdec cint class clng cobj const continue csbyte cshort csng \
     cstr ctype custom declare default delegate dim directcast do each else elseif end enum \
     erase error event exit explicit finally for friend from function get gettype global gosub \
     goto handles if implements imports in inherits interface is isnot iterator let lib like \
     loop me mod module mustinherit mustoverride mybase myclass nameof namespace narrowing new \
     next not notinheritable notoverridable of on operator option optional or orelse overloads \
     overridable overrides paramarray preserve private property protected public raiseevent \
     readonly redim removehandler resume return select set shadows shared static step stop \
     strict structure sub synclock then throw to try trycast type typeof until using wend when \
     where while widening with withevents writeonly xor yield";
