set shell := ["bash", "-euo", "pipefail", "-c"]

export PATH := justfile_directory() + "/.dev-tools/bin:" + env("PATH")

python := env("PYTHON", "python3")
release_target := "x86_64-unknown-linux-musl"
appimage := "target/gitgrs-x86_64.AppImage"
dylint_version := "6.4.0"
cargo_locked := env("GITGRS_CARGO_LOCKED", "")
locked := if cargo_locked == "true" {
    "--locked"
  } else if cargo_locked =~ '^(false)?$' {
    ""
  } else {
    error("GITGRS_CARGO_LOCKED must be 'true', 'false', empty, or unset; got: " + cargo_locked)
  }

_default:
  @just --list

# Check everything but `dylint`, `verify` and `check-standalone`, which take tools of their own
all: check-python check-shell test-tools check-licences fmt build doc lint test

# Check the formatting
fmt:
  cargo fmt -- --check

# Build in debug mode
build:
  cargo build --workspace --all-targets {{locked}}

# Check the documentation
doc:
  RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --document-private-items {{locked}}

# Run Clippy
lint:
  cargo clippy --workspace --all-targets {{locked}} -- -D warnings

# Run the Rust tests
test *args:
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 cargo test --workspace --all-targets --no-fail-fast {{locked}} {{args}}
  cargo test --workspace --doc {{locked}}

# Install the pinned Dylint into .dev-tools
install-dylint:
  cargo install --locked --root .dev-tools --version {{dylint_version}} cargo-dylint dylint-link

# Run the perfectionist lints
dylint:
  RUSTFLAGS='-D warnings' cargo dylint --all -- --workspace --all-targets {{locked}}

# Apply what the perfectionist lints can fix, then reformat
fix-dylint:
  cargo dylint --all --fix -- --workspace --all-targets --allow-dirty --allow-staged
  cargo fmt

# Install the pinned Creusot release, its nightly and its solvers
install-creusot *args:
  {{python}} tools/install_creusot.py {{args}}

# Prove the verified crates
verify *args:
  {{python}} tools/verify_creusot.py {{args}}

# Run the program in a window that nobody sees, and write what it shows to a PNG
screenshot *args:
  cargo build --package gitgrs {{locked}}
  {{python}} tools/screenshot.py target/debug/gitgrs {{args}}

# Install the tools behind `coverage` and `mutants` into .dev-tools
install-test-tools:
  cargo install --locked --root .dev-tools cargo-llvm-cov@0.9.4 cargo-mutants@27.1.0

# Report what the tests ran, per file. A test that fails is for `just test` to report
coverage:
  #!/usr/bin/env bash
  set -euo pipefail
  export CARGO_TARGET_DIR="$PWD/target/coverage"
  cargo llvm-cov clean --workspace
  GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 cargo llvm-cov --workspace --all-targets --no-report --ignore-run-fail {{locked}}
  cargo llvm-cov report --lcov --output-path target/coverage/lcov.info
  cargo llvm-cov report --text --output-dir target/coverage
  cargo llvm-cov report --summary-only

# Print the lines no test ran, among those a range of commits adds
coverage-holes *range:
  {{python}} tools/coverage_holes.py target/coverage/lcov.info {{range}}

# Mutate the lines a range of commits changes, and list what no test notices
mutants *range:
  #!/usr/bin/env bash
  set -euo pipefail
  if [ -n "{{range}}" ]; then
    diff=$(mktemp)
    trap 'rm -f "$diff"' EXIT
    git diff "{{range}}" -- '*.rs' > "$diff"
    cargo mutants --workspace --in-diff "$diff"
  else
    cargo mutants --workspace
  fi

# Build the standalone release binary
build-release:
  cargo build --release --package gitgrs --target {{release_target}} {{locked}}

# Build in debug mode and install the program in ~/.local/bin
install-debug:
  cargo build --package gitgrs {{locked}}
  install -D target/debug/gitgrs "$HOME/.local/bin/gitgrs"

# Build the standalone release binary and install it in ~/.local/bin
install-release: build-release
  install -D target/{{release_target}}/release/gitgrs "$HOME/.local/bin/gitgrs"

# Check that the release binary asks the dynamic loader for nothing
check-standalone: build-release
  {{python}} tools/check_standalone.py target/{{release_target}}/release/gitgrs

# Build an AppImage of the standalone release binary in target
appimage: check-standalone
  {{python}} tools/build_appimage.py target/{{release_target}}/release/gitgrs {{appimage}}
  {{python}} tools/check_standalone.py {{appimage}}

# Collect the release binary, its AppImage and their checksums in dist
package: appimage
  {{python}} tools/package_release.py target/{{release_target}}/release/gitgrs {{release_target}} {{appimage}} dist

# Create the GitHub Release of a tag from dist. CI runs this, and nobody else should
publish-release ref:
  {{python}} tools/publish_release.py '{{ref}}' dist

# Write a version into Cargo.toml and Cargo.lock
version new:
  {{python}} tools/set_version.py '{{new}}'

# Collect the licences that the About window shows, after a change of the dependencies
licences:
  {{python}} tools/collect_licences.py {{release_target}}

# Check that the collected licences are up to date
check-licences:
  {{python}} tools/collect_licences.py {{release_target}} --check

# Check the types, the lints and the formatting of the Python
check-python:
  {{python}} -m mypy
  {{python}} -m ruff check
  {{python}} -m ruff format --check

# Apply what ruff can fix, then reformat
fix-python:
  {{python}} -m ruff check --fix
  {{python}} -m ruff format

# Check the shell scripts
check-shell:
  shellcheck .githooks/*

# Run the unit tests of the Python, or only those whose name holds the pattern
test-tools pattern="":
  {{python}} tools/run_tests.py {{pattern}}

# Check that a tag, the commit it points at and the stated versions all agree
verify-release ref commit="HEAD":
  {{python}} tools/verify_release.py '{{ref}}' '{{commit}}'

# Point git at the hooks in .githooks
install-git-hooks:
  git config core.hooksPath .githooks

# Stop git using the hooks in .githooks
uninstall-git-hooks:
  git config --unset core.hooksPath 2>/dev/null || true
