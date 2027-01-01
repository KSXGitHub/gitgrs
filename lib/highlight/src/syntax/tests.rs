use super::{COLLECTION, Syntax, aliases};
use crate::{Source, languages};
use pretty_assertions::{assert_eq, assert_ne};
use std::{collections::HashSet, path::Path};

/// Files by their names, and the syntaxes they have.
const FILES: &[(&str, &str)] = &[
    ("src/main.rs", "Rust"),
    ("Cargo.lock", "TOML"),
    ("lib.mjs", "JavaScript"),
    ("App.jsx", "TypeScriptReact"),
    ("index.astro", "TypeScriptReact"),
    ("tsconfig.jsonc", "JSON"),
    ("settings.json5", "JSON5"),
    ("dist/app.js.map", "JSON"),
    ("flake.lock", "JSON"),
    ("yarn.lock", "Yarn Lockfile"),
    ("Gemfile.lock", "Bundler Lockfile"),
    ("blink.ino", "C++"),
    ("kernel.cu", "C++"),
    ("point.h", "Objective-C++"),
    ("App.csproj", "XML"),
    ("App.sln", "Visual Studio Solution"),
    ("web.config", "XML"),
    ("build.ps1", "PowerShell"),
    ("schema.prisma", "Prisma"),
    ("index.cshtml", "HTML"),
    ("show.html.heex", "HTML (EEx)"),
    ("index.ejs", "HTML (Rails)"),
    ("page.liquid", "HTML (Twig)"),
    ("page.hbs", "Handlebars"),
    ("a.service", "INI"),
    (".npmrc", "INI"),
    ("Containerfile", "Dockerfile"),
    ("justfile", "just"),
    (".justfile", "just"),
    ("ci.just", "just"),
    ("APKBUILD", "Bourne Again Shell (bash)"),
    (".envrc", "Bourne Again Shell (bash)"),
    ("WORKSPACE", "Python"),
    ("BUILD", "Python"),
    ("BUILD.bazel", "Python"),
    (".dockerignore", "Git Ignore"),
    (".github/CODEOWNERS", "Code Owners"),
    (".prettierrc", "YAML"),
    (".eslintrc", "JSON"),
    (".clang-format", "YAML"),
    ("boot.S", "GNU Assembly"),
    ("boot.s", "GNU Assembly"),
    ("boot.asm", "x86_64 Assembly"),
    ("link.ld", "Linker Script"),
    ("vmlinux.lds.S", "Linker Script"),
    ("board.dtsi", "Device Tree"),
    ("lit.hlsl", "HLSL"),
    ("blur.gdshader", "GLSL"),
    ("main.tscn", "INI"),
    ("Main.hx", "Haxe"),
    ("vi.po", "Gettext"),
    ("meson.build", "Meson"),
    ("server.R", "R"),
    ("main.C", "C++"),
    ("main.c", "C"),
    ("Program.fs", "F#"),
];

fn name_of(path: &str, first_line: &str) -> Option<&'static str> {
    let path = Path::new(path);
    Syntax::of(&Source { path, first_line }).map(Syntax::name)
}

#[test]
fn a_file_has_the_syntax_of_its_name() {
    for (path, syntax) in FILES {
        assert_eq!(name_of(path, ""), Some(*syntax), "{path}");
    }
}

#[test]
fn the_case_of_an_extension_matters_only_where_it_is_known() {
    assert_eq!(name_of("FOO.JSON", ""), Some("JSON"));
    assert_eq!(name_of("Build.PS1", ""), Some("PowerShell"));
    assert_eq!(name_of("README.MD", ""), Some("Markdown"));
    assert_eq!(name_of("MAIN.C", ""), Some("C++"));
}

/// The longest extension that is known decides, unless the last one marks a template.
#[test]
fn a_file_with_several_extensions_has_the_syntax_that_says_most() {
    let expected = [
        ("a.html.erb", "HTML (Rails)"),
        ("a.js.erb", "JavaScript (Rails)"),
        ("a.sql.erb", "SQL (Rails)"),
        ("a.min.js", "JavaScript"),
        ("app.module.ts", "TypeScript"),
        ("foo.vcxproj.filters", "XML"),
        ("config.toml.tmpl", "TOML"),
        ("config.yaml.gotmpl", "YAML"),
        ("index.html.tmpl", "Go Template"),
        ("helpers.tpl", "Go Template"),
        ("NOTES.txt.tmpl", "Go Template"),
    ];
    for (path, syntax) in expected {
        assert_eq!(name_of(path, ""), Some(syntax), "{path}");
    }
}

#[test]
fn an_extension_that_is_not_known_is_left_out() {
    let expected = [
        ("config.yaml.example", Some("YAML")),
        ("main.rs.orig", Some("Rust")),
        ("Dockerfile.dev", Some("Dockerfile")),
        ("Kconfig.debug", Some("Kconfig")),
        ("Makefile.unix", Some("Makefile")),
        // These are words that happen to be extensions.
        ("json.backup", None),
        ("go.old", None),
        // The lock file of a tool does not look like the file of the tool.
        ("Puppetfile.lock", None),
    ];
    for (path, syntax) in expected {
        assert_eq!(name_of(path, ""), syntax, "{path}");
    }
}

#[test]
fn the_first_line_decides_between_languages_that_share_an_extension() {
    let expected = [
        ("Form.cls", "VERSION 1.0 CLASS", "Visual Basic"),
        ("thesis.cls", r"\NeedsTeXFormat{LaTeX2e}", "TeX"),
        ("light.fs", "#version 330 core", "GLSL"),
        ("list.fs", "module List", "F#"),
        ("plot.m", "% Draws it", "MATLAB"),
        ("view.m", "#import <UIKit/UIKit.h>", "Objective-C"),
        ("vi.ts", r#"<?xml version="1.0"?>"#, "XML"),
        ("vi.ts", "export const a = 1;", "TypeScript"),
        ("Plus.v", "(* Addition *)", "Rocq"),
        ("plus.v", "module plus;", "Verilog"),
        ("db.inc", "<?php", "PHP"),
        ("foo.png.meta", "fileFormatVersion: 2", "YAML"),
    ];
    for (path, line, syntax) in expected {
        assert_eq!(name_of(path, line), Some(syntax), "{path} {line}");
    }
}

#[test]
fn a_mode_wins_over_the_name() {
    assert_eq!(name_of("a.h", "// -*- C++ -*-"), Some("C++"));
    assert_eq!(name_of("conf.txt", "# vim: ft=nginx"), Some("nginx"));
    assert_eq!(name_of("notes", "# vim: ft=text"), None);
    assert_eq!(name_of("main.rs", "// vim: ft=absent"), Some("Rust"));
}

#[test]
fn a_script_has_the_syntax_of_its_interpreter() {
    let bash = "Bourne Again Shell (bash)";
    let expected = [
        ("run", "#!/bin/sh", bash),
        ("run", "\u{feff}#!/usr/bin/env python3.12", "Python"),
        (
            "run",
            "#!/usr/bin/env -S deno run --allow-net",
            "TypeScript",
        ),
        ("run", "#!/usr/bin/env node", "JavaScript"),
        ("run", "#!/usr/bin/env nu", "Nushell"),
        ("run", "#!/usr/bin/env -S just --justfile", "just"),
        ("run", "#!/usr/bin/pwsh", "PowerShell"),
        // A name without an extension may be the extension of something else.
        ("build", "#!/bin/bash", bash),
        ("build.rs", "#!/bin/bash", "Rust"),
        ("run.unknown", "#!/usr/bin/perl -w", "Perl"),
    ];
    for (path, line, syntax) in expected {
        assert_eq!(name_of(path, line), Some(syntax), "{path} {line}");
    }
}

#[test]
fn a_file_that_nothing_says_anything_about_has_no_syntax() {
    for path in ["notes.unknown", "notes.txt", "LICENSE", "", ".", "a."] {
        assert_eq!(name_of(path, "Some words"), None, "{path}");
    }
    assert_eq!(name_of("document", r#"<?xml version="1.0"?>"#), Some("XML"));
    assert_eq!(name_of("Level.unity", "%YAML 1.1"), Some("YAML"));
}

#[test]
fn every_alias_stands_for_a_syntax() {
    let files = aliases::FILES.iter().map(|(syntax, _)| syntax);
    let modes = aliases::MODES.iter().map(|(syntax, _)| syntax);
    let shared = aliases::SHARED.iter().map(|(.., syntax)| syntax);
    for name in files.chain(modes).chain(shared) {
        assert_eq!(Syntax::named(name).map(Syntax::name), Some(*name));
    }
}

#[test]
fn every_name_has_one_syntax() {
    let aliases = aliases::FILES.iter().map(|(_, names)| *names);
    let described = languages::ALL.iter().map(|language| language.files);
    let mut seen = HashSet::new();
    for name in aliases.chain(described).flat_map(str::split_whitespace) {
        assert!(seen.insert(name), "{name}");
    }
}

/// What the collection says about a name, in the same case.
fn collected(name: &str) -> Option<&'static str> {
    let known = COLLECTION.syntaxes().iter().rfind(|syntax| {
        let mut extensions = syntax.file_extensions.iter();
        extensions.any(|extension| extension == name)
    });
    known.map(|syntax| syntax.name.as_str())
}

/// An alias that changes nothing hides the ones that do.
#[test]
fn no_alias_repeats_what_is_known() {
    for (syntax, names) in aliases::FILES {
        for name in names.split_whitespace() {
            assert_ne!(collected(name), Some(*syntax), "{name}");
        }
    }
    for (syntax, modes) in aliases::MODES {
        for mode in modes.split_whitespace() {
            let known = Syntax::named(mode).or_else(|| Syntax::of_extension(mode));
            assert_ne!(known.map(Syntax::name), Some(*syntax), "{mode}");
        }
    }
}
