//! Languages that describe data and interfaces.

use super::parts::{
    C_COMMENT, CALL, CAPITALISED, HASH_COMMENT, HYPHENATED, LABEL, NESTED_COMMENT, NUMBER,
    QUOTED_TEXT, TEXT,
};
use crate::language::{Class, Language, Rule};

pub(super) const CAPN_PROTO: Language = Language {
    name: "Cap'n Proto",
    files: "capnp",
    ignores_case: false,
    rules: &[
        HASH_COMMENT,
        TEXT,
        Rule::Match(Class::Number, r"@(?:0x[0-9a-fA-F]+|[0-9]+)"),
        Rule::Match(Class::Attribute, r"\$[A-Za-z][\w.]*"),
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(struct|enum|interface|annotation)\s+(\w+)",
        ),
        Rule::Words(
            Class::Keyword,
            "struct enum interface union group import using const annotation extends",
        ),
        Rule::Words(Class::Constant, "true false void inf nan"),
        CAPITALISED,
        NUMBER,
    ],
};

pub(super) const FLATBUFFERS: Language = Language {
    name: "FlatBuffers",
    files: "fbs",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(table|struct|enum|union|rpc_service|root_type)\s+(\w+)",
        ),
        Rule::Words(
            Class::Keyword,
            "namespace include native_include table struct enum union root_type \
             file_identifier file_extension attribute rpc_service",
        ),
        Rule::Words(
            Class::Type,
            "bool byte ubyte short ushort int uint float long ulong double int8 uint8 int16 \
             uint16 int32 uint32 int64 uint64 float32 float64 string",
        ),
        Rule::Words(Class::Constant, "true false null inf nan"),
        LABEL,
        CAPITALISED,
        NUMBER,
    ],
};

pub(super) const PRISMA: Language = Language {
    name: "Prisma",
    files: "prisma",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"^\s*(model|enum|type|view|datasource|generator)\s+(\w+)",
        ),
        Rule::Match(Class::Attribute, r"@@?[a-z][\w.]*"),
        Rule::Match(Class::Attribute, r"^\s*\w+(?=\s*=)"),
        LABEL,
        CAPITALISED,
        Rule::Words(Class::Constant, "true false null"),
        CALL,
        NUMBER,
    ],
};

pub(super) const THRIFT: Language = Language {
    name: "Thrift",
    files: "thrift",
    ignores_case: false,
    rules: &[
        C_COMMENT,
        HASH_COMMENT,
        TEXT,
        QUOTED_TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(struct|union|exception|enum|senum|service|extends)\s+([\w.]+)",
        ),
        Rule::Words(
            Class::Keyword,
            "namespace include cpp_include const typedef enum senum struct union exception \
             service extends throws required optional oneway async reference",
        ),
        Rule::Words(
            Class::Type,
            "bool byte i8 i16 i32 i64 double string binary uuid slist map set list void \
             cpp_type",
        ),
        Rule::Words(Class::Constant, "true false"),
        CALL,
        NUMBER,
    ],
};

pub(super) const WIT: Language = Language {
    name: "WebAssembly Interface Type",
    files: "wit",
    ignores_case: false,
    rules: &[
        NESTED_COMMENT,
        Rule::Match(Class::Number, r"@[0-9]+(?:\.[0-9]+)*(?:[-+][\w.+-]*)?"),
        Rule::Match(Class::Attribute, r"@[a-z]+"),
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(interface|world|record|variant|enum|flags|resource|type)\s+(%?[a-z][\w-]*)",
        ),
        Rule::Groups(
            &[Class::Function, Class::Keyword],
            r"((?<![\w-])%?[a-z][\w-]*)\s*:\s*((?:(?:async|static)\s+)*func)\b",
        ),
        Rule::Words(Class::Type, "error-context"),
        HYPHENATED,
        Rule::Words(
            Class::Keyword,
            "package interface world import export include use as with type record variant \
             enum flags resource func static constructor async",
        ),
        Rule::Words(
            Class::Type,
            "u8 u16 u32 u64 s8 s16 s32 s64 f32 f64 char bool string list option result tuple \
             map borrow own future stream",
        ),
        NUMBER,
    ],
};
