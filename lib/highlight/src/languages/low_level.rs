//! Languages close to the machine.

use super::parts::{C_COMMENT, CALL, DIRECTIVE, HASH_COMMENT, NUMBER, QUOTED_TEXT, QUOTES, TEXT};
use crate::language::{Class, Language, Rule};

pub(super) const ASSEMBLY: Language = Language {
    name: "GNU Assembly",
    files: "s S",
    ignores_case: false,
    rules: &[
        DIRECTIVE,
        // A hash sign right before an operand marks a constant.
        Rule::Match(Class::Comment, r"^\s*#.*"),
        Rule::Groups(&[Class::Comment], r"\s(#(?:\s.*)?)\n"),
        Rule::Groups(&[Class::Comment], r"(?:^|\s)(@\s.*)"),
        C_COMMENT,
        TEXT,
        Rule::Match(Class::Text, r"'(?:\\.|[^\\\n])'?"),
        Rule::Groups(&[Class::Function], r"^\s*([A-Za-z_.$][\w.$]*):"),
        Rule::Match(Class::Variable, r"%[a-z][a-z0-9]*\b"),
        Rule::Groups(&[Class::Attribute], r"(?:^|[\s;:])(\.[A-Za-z_]\w*)"),
        CALL,
        Rule::Groups(&[Class::Keyword], r"(?:^|;|:)\s+([A-Za-z][\w.]*)"),
        Rule::Match(
            Class::Variable,
            r"\b(?:[xwrvqdsbh][0-9]{1,2}|[ast][0-9]{1,2}|f[ats]?[0-9]{1,2}|sp|lr|pc|fp|ip|ra|gp|tp|zero|xzr|wzr|cpsr|spsr)\b",
        ),
        NUMBER,
    ],
};

pub(super) const DEVICE_TREE: Language = Language {
    name: "Device Tree",
    files: "dts dtsi dtso",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        Rule::Match(Class::Keyword, r"/[a-z][a-z0-9-]*/"),
        DIRECTIVE,
        TEXT,
        QUOTED_TEXT,
        Rule::Groups(&[Class::Function], r"\b([A-Za-z_]\w*):"),
        Rule::Match(Class::Variable, r"&[A-Za-z_]\w*"),
        Rule::Groups(
            &[Class::Tag, Class::Number],
            r"(/|(?<![\w,.+-])[A-Za-z][\w,.+-]*)(?:@([0-9a-fA-F,]+))?\s*\{",
        ),
        Rule::Groups(&[Class::Attribute], r"([\w#][\w,.+?#-]*)\s*=[^=]"),
        Rule::Groups(&[Class::Attribute], r"^\s*([a-z#][\w,.+?#-]*);"),
        CALL,
        NUMBER,
    ],
};

pub(super) const G_CODE: Language = Language {
    name: "G-code",
    files: "gcode nc ngc gco",
    ignores_case: true,
    rules: &[
        Rule::Match(Class::Comment, ";.*"),
        Rule::region(Class::Comment, [r"\(", r"\)|\n"], &[]),
        Rule::region(Class::Text, QUOTES, &[]),
        Rule::Match(Class::Keyword, r"\b[gmt][0-9]+(?:\.[0-9]+)?"),
        Rule::Match(Class::Function, r"\bo(?:<\w+>|[0-9]+)"),
        Rule::Words(
            Class::Keyword,
            "and break call continue do else elseif endif endrepeat endsub endwhile eq exists ge \
             gt if le lt mod ne or repeat return sub while xor",
        ),
        Rule::Groups(
            &[Class::Attribute, Class::Number],
            r"([a-z])\s*([-+]?[0-9]*\.?[0-9]+)",
        ),
        Rule::Match(Class::Variable, r"#(?:<\w+>|[0-9]+)"),
        NUMBER,
    ],
};

pub(super) const LINKER_SCRIPT: Language = Language {
    name: "Linker Script",
    files: "ld lds ldscript lds.S ld.S lds.h link.x memory.x",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        DIRECTIVE,
        HASH_COMMENT,
        Rule::region(Class::Text, QUOTES, &[]),
        Rule::Words(
            Class::Keyword,
            "SECTIONS MEMORY PHDRS ENTRY OUTPUT_FORMAT OUTPUT_ARCH OUTPUT INPUT GROUP \
             AS_NEEDED INCLUDE SEARCH_DIR STARTUP TARGET ASSERT EXTERN VERSION PROVIDE \
             PROVIDE_HIDDEN HIDDEN KEEP INSERT AFTER BEFORE OVERLAY NOLOAD READONLY COPY INFO \
             DSECT REGION_ALIAS LD_FEATURE NOCROSSREFS FORCE_COMMON_ALLOCATION CREATE_OBJECT_SYMBOLS \
             ONLY_IF_RO ONLY_IF_RW PT_NULL PT_LOAD PT_DYNAMIC PT_INTERP PT_NOTE PT_TLS \
             FILEHDR FLAGS AT SUBALIGN global local extern",
        ),
        Rule::Words(
            Class::Function,
            "ABSOLUTE ADDR ALIGN ALIGNOF BLOCK BYTE CONSTANT CONSTRUCTORS DATA_SEGMENT_ALIGN \
             DATA_SEGMENT_END DATA_SEGMENT_RELRO_END DEFINED EXCLUDE_FILE FILL LENGTH LOADADDR \
             LOG2CEIL LONG MAX MIN NEXT ORIGIN QUAD SEGMENT_START SHORT SIZEOF \
             SIZEOF_HEADERS SORT SORT_BY_ALIGNMENT SORT_BY_INIT_PRIORITY SORT_BY_NAME SQUAD",
        ),
        Rule::Groups(&[Class::Tag], r"(?:^|[\s(*])(\.[A-Za-z_][\w.]*)"),
        Rule::Match(Class::Tag, r"/DISCARD/"),
        CALL,
        NUMBER,
    ],
};

pub(super) const TABLEGEN: Language = Language {
    name: "TableGen",
    files: "td",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        DIRECTIVE,
        Rule::region(Class::Text, [r"\[\{", r"\}\]"], &[]),
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(class|def|defm|multiclass|defvar|defset|deftype)\s+(\w+)",
        ),
        Rule::Words(
            Class::Keyword,
            "assert class def defm defset deftype defvar dump else field foreach if in include \
             let multiclass then",
        ),
        Rule::Words(Class::Type, "bit bits code dag int list string"),
        Rule::Words(Class::Constant, "true false"),
        Rule::Match(Class::Function, r"![a-z]\w*"),
        Rule::Match(Class::Variable, r"\$\w+"),
        NUMBER,
    ],
};

pub(super) const WEBASSEMBLY: Language = Language {
    name: "WebAssembly Text",
    files: "wat wast watm",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, ";;.*"),
        Rule::region(Class::Comment, [r"\(;", r";\)"], &[Rule::Itself]),
        Rule::region(
            Class::Text,
            QUOTES,
            &[Rule::Match(
                Class::Escape,
                r"\\(?:[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)",
            )],
        ),
        Rule::Match(Class::Variable, r#"\$[^\s()",;\[\]{}]+"#),
        Rule::Match(Class::Attribute, r"\b(?:offset|align)(?==)"),
        Rule::Match(
            Class::Function,
            r"\b(?:[if](?:32|64|8|16)(?:x[0-9]+)?|v128|local|global|memory|table|ref|struct|array|elem|data|extern|any|i31)\.[\w.]+",
        ),
        Rule::Words(
            Class::Type,
            "i8 i16 i32 i64 f32 f64 v128 funcref externref anyref eqref i31ref structref \
             arrayref nullref exnref any eq noextern nofunc",
        ),
        Rule::Words(
            Class::Function,
            "br_table br_if br_on_null br_on_non_null br_on_cast br_on_cast_fail br \
             call_indirect call_ref return_call_indirect return_call_ref return_call call drop \
             select return unreachable nop throw_ref throw rethrow",
        ),
        Rule::Words(
            Class::Keyword,
            "module binary quote definition instance func param result local global memory \
             table elem data type import export start block loop if then else end offset \
             declare mut item rec sub final struct array field extern ref tag try_table try \
             catch_all_ref catch_all catch_ref catch do delegate shared pagesize register \
             invoke get assert_return assert_trap assert_invalid assert_malformed \
             assert_unlinkable assert_exhaustion assert_exception either",
        ),
        Rule::Match(
            Class::Number,
            r"[-+]?\b(?:0x[0-9a-fA-F_]+(?:\.[0-9a-fA-F_]*)?(?:[pP][-+]?[0-9_]+)?|[0-9][0-9_]*(?:\.[0-9_]*)?(?:[eE][-+]?[0-9_]+)?|inf\b|nan\b(?::[\w:]+)?)",
        ),
    ],
};
