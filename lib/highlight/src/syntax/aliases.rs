//! Names that the collection of syntaxes does not know, and the syntaxes that fit them.

/// The names and the extensions of files, by the syntax they get. They win over what the
/// collection says.
pub(super) const FILES: &[(&str, &str)] = &[
    (
        "Bourne Again Shell (bash)",
        "ksh mksh bats command .envrc zsh-theme APKBUILD .kshrc .xinitrc .xprofile .xsession \
         .xsessionrc tmux.conf sbatch slurm",
    ),
    ("C", "y yy yacc ispc"),
    ("C#", "cake"),
    (
        "C++",
        "ino cu cuh tcc tpp txx ixx cppm cxxm ccm c++m ii metal",
    ),
    ("CSS", "qss wxss"),
    (
        "Cabal",
        "cabal.project cabal.project.local cabal.project.freeze",
    ),
    ("Clojure", "bb cljd fnl"),
    ("Dockerfile", "Containerfile"),
    ("Elixir", "mix.lock"),
    (
        "Erlang",
        "app.src rebar.config rebar.lock sys.config xrl yrl",
    ),
    ("F#", "fs"),
    ("Fortran (Modern)", "cuf f18"),
    ("GLSL", "gdshader gdshaderinc glslv glslf glslinc"),
    (
        "Git Ignore",
        ".dockerignore .containerignore .npmignore .eslintignore .prettierignore \
         .stylelintignore .markdownlintignore .helmignore .gcloudignore .vscodeignore .ignore \
         .rgignore .fdignore .cfignore .slugignore",
    ),
    ("Gosum", "go.work.sum"),
    ("Groovy", "nf nextflow.config"),
    ("HTML", "cshtml razor vbhtml wxml"),
    ("HTML (EEx)", "heex eex leex"),
    ("HTML (Rails)", "ejs"),
    ("HTML (Twig)", "liquid njk nunjucks"),
    ("Haskell", "hsc hs-boot agda dhall"),
    (
        "INI",
        "service socket timer mount automount target path slice scope swap link netdev \
         network nspawn container volume kube desktop.in theme .npmrc .yarnrc .pypirc \
         .flake8 .gitreview .SRCINFO flatpakref flatpakrepo cnf tscn tres godot import \
         gdextension pylintrc",
    ),
    (
        "JSON",
        "jsonc jsonl ndjson geojson topojson jsonld webmanifest har sarif gltf avsc arb mcmeta \
         code-workspace code-snippets importmap tsbuildinfo xcstrings excalidraw js.map css.map \
         mjs.map flake.lock deno.lock bun.lock composer.lock conan.lock Package.resolved \
         .babelrc .swcrc .eslintrc .jshintrc .jscsrc .bowerrc .arcconfig .arclint \
         .watchmanconfig .markdownlintrc .nycrc .all-contributorsrc .hintrc kicad_pro",
    ),
    ("Java", "apex trigger aj jsh pde pbxproj"),
    ("Java Properties", "ftl pc pc.in"),
    (
        "JavaScript",
        "mjs cjs es es6 jsm jscad js.snap jsx.snap ts.snap tsx.snap",
    ),
    ("LaTeX", "tikz dtx ins bbx cbx lbx"),
    (
        "Lisp",
        "emacs spacemacs asd dune dune-project dune-workspace sexp yuck smt smt2 kicad_sch \
         kicad_pcb kicad_mod kicad_sym",
    ),
    ("Lua", "luau rockspec nse wlua .luacheckrc .busted"),
    ("MATLAB", "octave"),
    ("Makefile", "Kbuild am"),
    (
        "Markdown",
        "mdx mkd mkdn mdwn mdtxt mdtext mdc livemd rmd qmd",
    ),
    ("Objective-C++", "h"),
    ("Pascal", "lpr dpk lfm dfm fmx"),
    ("Perl", "psgi plx cpanfile"),
    (
        "Python",
        "BUILD BUCK WORKSPACE WORKSPACE.bzlmod Tiltfile DEPS .gclient star gn gni mojo smk \
         wsgi sage tac xsh",
    ),
    ("QML", "qbs qmltypes"),
    ("R", "Rprofile.site"),
    (
        "Ruby",
        "rbi rbs ru .pryrc Dangerfile Steepfile Puppetfile Capfile Matchfile Gymfile Pluginfile",
    ),
    ("Racket", "rktl rktd"),
    ("Rust", "rs.in lalrpop cairo move nr sw"),
    ("SCSS", "pcss postcss"),
    ("SQL", "psql pgsql mysql tsql plsql pls pks pkb hql"),
    ("Scala", "mill"),
    ("Swift", "swiftinterface"),
    ("Tcl", "exp itk tk tm xdc sdc qsf"),
    ("Terraform", "nomad tofu"),
    ("TypeScriptReact", "jsx astro"),
    ("Verilog", "va vams"),
    (
        "XML",
        "csproj fsproj vbproj vcproj vcxproj vcxproj.filters vcxproj.user sqlproj wixproj shproj \
         esproj njsproj pyproj proj projitems props targets nuspec slnx resx xsl ui glade plist stringsdict \
         entitlements storyboard xib xcscheme xcworkspacedata tmLanguage tmTheme tmPreferences \
         tmSnippet sublime-snippet axaml wxs wxi wxl launch urdf xacro kml gpx dae x3d musicxml \
         xliff xlf qrc iml .classpath .project .cproject ecore xmi pom rdf owl wsdl wadl xul \
         xspf fxml jrxml mathml ps1xml natvis runsettings ruleset appxmanifest vsixmanifest \
         app.manifest web.config app.config packages.config nuget.config dita ditamap docbook \
         dbk xht admx adml mxml ncx opf drawio bpmn dmn vssettings DotSettings lpi lpk lps",
    ),
    (
        "YAML",
        ".clang-format .clang-tidy .clangd .gemrc .yamllint .prettierrc .stylelintrc \
         .lintstagedrc .commitlintrc .releaserc .condarc cff eyaml sls raml dvc ksy \
         yaml-tmlanguage Podfile.lock pubspec.lock Chart.lock buf.lock pixi.lock",
    ),
];

/// What editors and interpreters call a language, by its syntax. A mode that is the name of a
/// syntax or one of its extensions needs no entry.
pub(super) const MODES: &[(&str, &str)] = &[
    ("ANTLR", "antlr4"),
    ("AWK", "gawk mawk nawk"),
    ("AppleScript", "osascript"),
    (
        "Bourne Again Shell (bash)",
        "shell-script shell dash busybox bashrc",
    ),
    ("C#", "csharp"),
    ("C++", "arduino cuda opencl"),
    ("Clojure", "babashka"),
    ("Fortran (Modern)", "fortran"),
    ("GDScript (Godot Engine)", "gdscript"),
    ("GNU Assembly", "asm gas"),
    ("Gherkin", "cucumber"),
    ("Groff/troff", "nroff"),
    ("Groovy", "nextflow"),
    ("HTML (Jinja2)", "htmldjango"),
    ("HTML (Rails)", "eruby"),
    ("Haskell", "runghc runhaskell"),
    ("INI", "conf conf-unix conf-windows dosini systemd"),
    ("JavaScript", "js2 js-jsx node nodejs gjs qjs zx"),
    ("LaTeX", "plaintex context"),
    ("Linker Script", "ld-script"),
    (
        "Lisp",
        "emacs-lisp lisp-interaction common-lisp scheme guile sbcl",
    ),
    ("Lua", "luajit"),
    ("M4", "autoconf config"),
    (
        "Makefile",
        "makefile-gmake makefile-bsdmake makefile-automake gmake",
    ),
    ("OCaml", "tuareg caml"),
    ("Objective-C", "objc"),
    ("Objective-C++", "objcpp"),
    ("Perl", "cperl"),
    ("Plain Text", "text fundamental"),
    ("PowerShell", "pwsh"),
    ("Python", "pypy ipython uv sage-shell starlark"),
    ("R", "ess-r littler Rscript"),
    ("Raku", "perl6"),
    ("Ruby", "jruby enh-ruby truffleruby"),
    ("Rust", "rustic rust-script cargo"),
    ("Scala", "amm scala-cli"),
    ("Tcl", "tclsh wish expect"),
    ("TypeScript", "deno bun ts-node tsx"),
    ("TypeScriptReact", "javascriptreact"),
    ("VimL", "nvim"),
    ("XML", "nxml sgml docbk"),
    ("YAML", "ansible-playbook helm"),
];

/// Extensions that two languages share. Each has the start of a first line that only the rarer
/// language has, and the syntax of that language.
pub(super) const SHARED: &[(&str, &str, &str)] = &[
    ("cls", "VERSION ", "Visual Basic"),
    ("fs", "#version", "GLSL"),
    ("ftl", "<", "HTML"),
    ("inc", "<?php", "PHP"),
    ("m", "%", "MATLAB"),
    ("m", "classdef ", "MATLAB"),
    ("m", "function ", "MATLAB"),
    ("meta", "fileFormatVersion:", "YAML"),
    ("ts", "<?xml", "XML"),
    ("v", "(*", "Rocq"),
    ("v", "From ", "Rocq"),
    ("v", "Require ", "Rocq"),
];
