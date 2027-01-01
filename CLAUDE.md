# Working on gitgrs

gitgrs is a graphical git repository viewer. [`README.md`](README.md) says what
it does and who it is for; this file says how to change it. It is also exposed
as `AGENTS.md`, a symlink. Edit `CLAUDE.md` only.

## Requirements every change keeps

- **The release binary is standalone.** It links no shared library and runs no
  program of its own accord: no `libgit2`, no `git`, no `ssh`, no GUI toolkit
  behind `dlopen`. `just check-standalone` reads the built binary and fails on a
  dynamic section that names a library. The programs it may start are the ones
  the user configured: a git hook, a filter, a custom action, a signing program, a
  credential helper, an SSH command.
- **No crate here uses `unsafe`.** The workspace forbids it, and a lint that is
  forbidden cannot be allowed by an attribute. Use the safe interface of a
  dependency instead, or do it another way.
- **Nothing panics.** See [Panics](#panics).
- **The frame loop never waits.** See [Threads](#threads).
- **Bytes stay bytes.** A path, a ref name, an author and a message need not be
  UTF-8. Keep the bytes for git and convert lossily for display alone.
- **Gitg is the inspiration, not the specification.** A feature need not exist in
  Gitg, nor look or work as it does there.
- **No code comes from Gitg.** Gitg is under the GPL and this repository is under
  the MIT licence. Do not copy Gitg's source, icons, UI files, style sheets or
  translations, and do not translate its source into Rust. Watching how it
  behaves and reading its manual are fine.

## Layout

```text
bin/gitgrs    the program: the command line and the start-up
lib/          the crates it is built from, one concern each
tools/        the commands that the justfile and the git hooks run, in Python
tools/lib/    what those commands are built from
tools/tests/  their unit tests
```

Every crate says in its crate doc what it is for. The workspace `Cargo.toml`
declares the members, the dependencies, the lints and the package properties,
and a member inherits all of them. A member states a dependency as
`name.workspace = true`. An item that no other crate uses is `pub(crate)` or tighter.

The commands in `tools/` write to stdout what another program reads, and to stderr
what they tell a person.

The code in `lib/` is layered: the verified crates do no I/O, the git engine
knows nothing of the GUI, and the GUI reaches the window system through
`gitgrs-platform` alone.

## Panics

A GUI that panics loses what the user typed, so Clippy denies indexing, slicing,
unchecked arithmetic, `unwrap`, `expect`, and the methods that `clippy.toml` lists.
It does not see every call that can panic. Among those to look out for are
`map[&key]`, `clamp` with its bounds the wrong way round, `drain` beyond the end,
`step_by(0)`, and a width of more than `u16::MAX` in a format string.

- Prefer a form that cannot fail: `get`, `split_at_checked`, an iterator,
  `saturating_add`, `checked_div`.
- Pick the operator by meaning. A screen coordinate saturates, a hash wraps, and
  a count that would overflow is an error.
- Do not silence one of these lints outside a test. Where the compiler cannot
  see that a call is safe, restructure the code until it can, or return an error.
  A verified crate may expect the lints on indexing and arithmetic, because
  Creusot proves that neither panics there.
- A dependency can still panic. Work on user data runs behind
  `gitgrs_worker`, which turns a panic into an error the window shows.

Tests may panic; that is how they fail.

## Threads

The frame loop draws what is already in memory. Anything that reads a
repository, a file, a socket or the output of a program is a job for
`gitgrs_worker`, and a job checks its `Cancel` token between units of work.

A list draws the rows on screen and no others, so its cost follows the height of
the window rather than the length of the history. A new view has to hold to that
with a million rows.

## Newtypes

A primitive that means something has a type that says so: `BranchName`,
`RepoPath`, `RefreshRate`. A newtype carries its own constructor and its own
checks, and exposes the primitive only where the primitive is needed. Two
adjacent parameters of one primitive type are the sign that one is missing.

Name things so that the name is the documentation: `UnifiedRow`, not `Row2`;
`commits_ahead`, not `n`.

## Taking a string apart

Build a non-trivial parser from `take_*` functions, each offered the input and
either consuming a prefix and handing back the remainder, or declining. The
parse that owns the input finishes by requiring the remainder to be empty; a
`take_*` never asserts the end of its input. A regular expression is right for
an anchored, total check and wrong for a scan, whose boundaries it hides.

Where a library already parses the format, use it.

## Choosing a collection

What decides between a `BTreeMap` and a `HashMap` is whether anything depends on
the order entries come back out in. That order reaches the reader when it
sequences a list, a menu or a file. Where it does not, either spelling is right,
and rewriting a working one is noise.

## Formal verification

The crates that depend on `creusot-std` are proved by
[Creusot](https://github.com/creusot-rs/creusot). Their contracts are
`#[cfg_attr(creusot, ...)]` attributes, so an ordinary build never sees them.

- Verify what is pure and has an invariant worth stating: index arithmetic, a
  layout, a merge of ranges. Keep I/O out of those crates.
- A contract says what a caller relies on. "Does not panic" is proved for every
  function; write down what it returns as well.
- A theorem is worth stating when a bug would break it and no single contract
  says it: a round trip, an ordering, a conservation law.
- Do not weaken a contract to make a proof pass. Strengthen the invariant, or
  change the code.

`just install-creusot` installs the pinned release once, and `just verify` proves
the crates.

## Validating a change

`just all` is the gate before committing. `just dylint` runs the perfectionist
lints and `just verify` runs the proofs; run the first after any change to Rust
and the second after a change to a verified crate. Do not use CI to find out.

`pip install -r tools/requirements.txt` installs what the scripts and their checks need.
After a change of the dependencies, `just licences` writes the file with the licences that
the About window shows.

If a tool cannot be installed, do what can be done without it, and say which check
did not run.

Screenshots, logs and other scratch files go outside the repository. Stage files by
name, so that none of them gets into a commit.

A change to what the window draws needs a look as well:
`just screenshot` runs the program against a repository under Xvfb and writes a
PNG.

## Tests

A test is worth keeping when it fails once the behaviour it claims to pin breaks.
Name it after that behaviour. A comment that describes the whole test is a `///`
block above `#[test]`, and is only worth writing where the name does not say it.

- Unit tests sit in `src/<module>/tests.rs`, declared by `#[cfg(test)] mod tests;`.
- Integration tests sit in `tests/`.
- A test of the git engine may run the `git` command to build a repository or to
  check a result, because git is the reference for both. No code that ships may.
- Take a calculation out of a function that draws, so that a test can reach it
  without a window.

### Failures a fixture cannot stage

A real fixture comes first: a temporary directory, a repository, a server on a
local port. What it cannot stage is a full disk, a rename that fails halfway
through a checkout, another user's environment, or a clock that stands still. Code
that depends on one of these reaches the operating system through `gitgrs-host`:

- Each capability is a trait with one associated function that takes no `self`,
  mirrors one function of `std`, and is named for it: `FsRename`, `EnvVar`, `Clock`.
  Anything built from several is a plain function.
- A function takes one type parameter, `Sys`, and names in its bounds the
  capabilities it uses and no others.
- The program passes `Host`, and the call site says so: `save_on::<Host>()`. The
  public function of a crate does that, so that `Sys` stays inside the crate.
- A test passes a unit struct that is named for how it behaves, such as `FullDisk`,
  and is declared inside the test. `delegate_to_host!` gives it the capabilities that
  should work as usual.
- What such a type has to remember is a `static` inside the test, so that no two
  tests share it.

Do not add a `Sys` that no test replaces.

## Writing

These conventions apply to every doc comment, comment, commit message and
markdown file.

**Prefer a better name to a comment.** Write a comment for what the code cannot
say: why it is this way, what breaks otherwise, which bug in something else it
works around. Delete one that restates the line under it. Keep a doc comment to
the sentence its reader needs.

**Do not duplicate a fact.** Ask what would make a sentence go stale, and prefer
the form that cannot. A count over a list that can grow is a second copy of it. A
greppable predicate ("every crate that depends on `creusot-std`") outlives a list
of names. Do not paste real code into a guide, and do not describe what is still to
be written.

**Say what it does, not what it resembles.** "The guard is load-bearing" states
nothing to check; "without the guard, an empty repository divides by zero" does.
Avoid metaphors from other fields, unnamed standards ("worth the complexity"),
anthropomorphism and vogue phrases. Software's own terms (pass, walk, hook, lane)
are not the fault.

**Repeat the word.** A synonym signals a distinction. The same thing has the same
name in the code, the docs and the window.

**Every passage reads on its own.** Name a thing rather than writing "the function
above", and restate what "likewise" would have borrowed.

**No em dash between two clauses.** Restructure the sentence so that each clause
stands on its own.

**Shipped docs address the user.** `README.md` and the release notes may name only
what someone who downloaded the binary can reach. `README.md` changes audience at
the heading that says so.

**Links in `README.md` are absolute**, because it is read outside GitHub as well. Those
in other markdown files are relative.

Re-read new prose before committing, as a separate pass from writing it. The
[`review-prose`](.claude/skills/review-prose/SKILL.md) skill is that pass.

## Commits

Every commit follows [Conventional Commits](https://www.conventionalcommits.org/):
`type(scope): subject`, one line of at most 72 characters, the scope optional. One
commit per task. The `commit-msg` hook rejects anything else;
`just install-git-hooks` installs it. For a longer subject that is warranted,
`GITGRS_ALLOW_LONG_SUBJECT=true` skips the check of the length.

Never write a bare `#123` or a bare `@handle`: GitHub links the first to this
repository and notifies the second. Write `owner/repo#123`, and put the handle in
backticks.

## Releases

Releasing is the owner's decision. Never push a version tag unless asked to.

A release is a commit whose whole message is the version, with that version in
`Cargo.toml` and in `Cargo.lock`, and a tag of the same name. `just version 1.2.3`
writes the files. The hooks refuse a tag that disagrees, a commit that changes the
version without announcing it, and a release commit that changes anything else. The
first job of the deployment checks the tag again. A version with a
suffix, such as `1.2.3-rc.1`, is published as a pre-release.

## Skills

Each skill under `.claude/skills/` says in its `description` when it runs. Run it
at that point.
