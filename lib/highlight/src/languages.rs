//! The languages that this crate describes itself.

use crate::language::Language;
use std::sync::OnceLock;
use syntect::parsing::SyntaxSet;

mod builds;
mod data;
mod diagrams;
mod grammars;
mod low_level;
mod pages;
mod parts;
mod programs;
mod proofs;
mod schemas;
mod scripts;
mod shaders;

/// Every one of them.
pub(crate) const ALL: &[Language] = &[
    builds::BICEP,
    builds::KCONFIG,
    builds::M4,
    builds::MESON,
    builds::QMAKE,
    builds::RPM_SPEC,
    data::BUNDLER_LOCK,
    data::CODEOWNERS,
    data::GETTEXT,
    data::JSON5,
    data::KDL,
    data::RON,
    data::SOLUTION,
    data::YARN_LOCK,
    diagrams::GHERKIN,
    diagrams::MERMAID,
    diagrams::PLANTUML,
    grammars::ABNF,
    grammars::ANTLR,
    grammars::EBNF,
    grammars::PEST,
    low_level::ASSEMBLY,
    low_level::DEVICE_TREE,
    low_level::G_CODE,
    low_level::LINKER_SCRIPT,
    low_level::TABLEGEN,
    low_level::WEBASSEMBLY,
    pages::GO_TEMPLATE,
    pages::HANDLEBARS,
    pages::PUG,
    programs::GLEAM,
    programs::HAXE,
    programs::PKL,
    programs::RESCRIPT,
    programs::SLINT,
    programs::VALA,
    programs::VISUAL_BASIC,
    proofs::ROCQ,
    proofs::TLA,
    schemas::CAPN_PROTO,
    schemas::FLATBUFFERS,
    schemas::PRISMA,
    schemas::THRIFT,
    schemas::WIT,
    scripts::AUTOHOTKEY,
    scripts::JUST,
    scripts::NUSHELL,
    scripts::POWERSHELL,
    scripts::RAKU,
    shaders::HLSL,
    shaders::OPENSCAD,
    shaders::STAN,
];

/// The syntax of each language in [`ALL`], once a file has asked for it.
static SYNTAX_SETS: [OnceLock<Option<SyntaxSet>>; ALL.len()] =
    [const { OnceLock::new() }; ALL.len()];

/// The syntax of the language at an index of [`ALL`].
pub(crate) fn syntax_set(index: usize) -> Option<&'static SyntaxSet> {
    let language = ALL.get(index)?;
    let set = SYNTAX_SETS.get(index)?;
    let set = set.get_or_init(|| language.syntax_set().ok());
    set.as_ref()
}
