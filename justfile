set shell := ["bash", "-euo", "pipefail", "-c"]

export PATH := justfile_directory() + "/.dev-tools/bin:" + env("PATH")

python := env("PYTHON", "python3")
release_target := "x86_64-unknown-linux-musl"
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

# Check everything that needs no prover
all: check-python check-shell test-tools fmt build doc lint test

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
  cargo test --workspace --all-targets {{locked}} {{args}}

# Build the standalone release binary
build-release:
  cargo build --release --package gitgrs --target {{release_target}} {{locked}}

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
