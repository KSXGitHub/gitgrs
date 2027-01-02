# gitgrs

A graphical git repository viewer for Linux, inspired by GNOME's
[Gitg](https://gitlab.gnome.org/GNOME/gitg) and written from scratch in Rust.

![The history of a repository, a commit and its changes](https://ksxgithub.github.io/gitgrs-binary-assets/screenshot.png)

- **One file, no dependencies.** The program links no shared library and needs neither
  GTK nor `libgit2` nor the `git` command.
- **The window does not wait.** Reading, comparing and highlighting happen in the
  background, and a list draws only the rows you see. Long histories, large changes and
  long lines stay smooth.
- **Any bytes will do.** File names, authors and messages need not be valid Unicode.

## What it does

**History.** Browse branches, remotes, tags and stashes with their graph. Branches with
the same prefix, such as `fix/`, are grouped. Search by message, author or commit id, and
limit the history to some paths. See the changes of a commit, or every file of the
repository as it was at that commit. Only the first lines of a long message are above the
changes until you ask for the rest. Click the name of an author or a co-author to find their
accounts on GitHub, GitLab, Forgejo or Gitea, if the repository has remotes there.

**Changes.** Side by side or in one column, with the syntax highlighted. Pictures can be
compared side by side, with a slider, blended, or by their difference.

**Commit.** Stage, unstage and discard files, hunks or single lines. Amend the last commit,
sign a commit off, or stash the changes. Your git hooks run as usual, and the spelling of
the message is checked if a Hunspell dictionary is installed.

**Branches and remotes.** Create, rename, delete, check out and merge branches. Tag and
cherry-pick commits. Fetch, push and clone over HTTPS, SSH or the git protocol.
Add commands of your own to the menus in your git configuration, written like the custom
actions of Gitg.

**Projects.** Without a repository, gitgrs lists the ones you opened before. Add them one by
one, or find all of them in a directory.

What other programs commit, fetch or stage appears by itself. Files that they edit are read
again when you come back to the window, or press `F5`.

## Install

Each of the [releases](https://github.com/KSXGitHub/gitgrs/releases) has the same program in
two forms. It runs on x86-64 Linux, under Wayland and under X11.

- **`gitgrs-x86_64-unknown-linux-musl`** is the program itself. Make it executable, and put it
  in a directory on your `PATH`, under the name `gitgrs`.
- **`gitgrs-x86_64.AppImage`** has an icon and an entry for the menu as well, which a program
  such as AppImageLauncher adds to your desktop. Make it executable and start it. It needs
  FUSE, with `fusermount` or `fusermount3`, which most distributions have. Where that does not
  work, take the other form.

GitHub attests that its own machines built these files from this repository. To check a
download, give it to the [GitHub CLI](https://cli.github.com):

```bash
gh attestation verify gitgrs-x86_64.AppImage --repo KSXGitHub/gitgrs
```

## Use

```bash
gitgrs            # the repository that holds the current directory
gitgrs ~/a ~/b    # a window for each
gitgrs --commit   # start with the changes to commit
gitgrs --all      # start with the history of every branch and tag
```

`gitgrs --help` lists the rest, and `Ctrl+?` shows the keyboard shortcuts.

Where the desktop offers both Wayland and X11, gitgrs uses X11. The Interface page of the
preferences has a box to use Wayland instead.

If text is too small or too large, set `GITGRS_SCALE` to the scale that you want, such as
`1.5`.

## If you come from Gitg

gitgrs starts with the list of repositories that Gitg has, and reads what Gitg keeps in the
git configuration, such as `gitg.mainline`. It does not read the preferences that Gitg
keeps in the desktop.

## What is missing

- Translations. The window speaks English only.
- Drag and drop. Files cannot be dropped on the window.

## Build it yourself

You need [Rust](https://rustup.rs), [`just`](https://just.systems), Python 3.11 or newer, and
a C compiler for the musl target (`musl-tools` on Debian and Ubuntu).

```bash
just package
```

This writes the binary, its AppImage and their checksums to `dist`. It downloads what builds
the AppImage once. `just install-release` puts the binary in `~/.local/bin` instead.
`just --list` shows the other commands, and
[`CLAUDE.md`](https://github.com/KSXGitHub/gitgrs/blob/master/CLAUDE.md) describes how the
code is organised.

## License

[MIT](https://github.com/KSXGitHub/gitgrs/blob/master/LICENSE.md). gitgrs is an independent
implementation: it contains no code, icons or translations of Gitg.

The "About" window shows the licences of the libraries in gitgrs. The AppImage begins with a
program of the AppImage project, under
[licences of its own](https://github.com/KSXGitHub/gitgrs/blob/master/assets/appimage-runtime.txt).
