//! The file `FETCH_HEAD`.

use super::Pair;
use gitgrs_fixture::Fixture;
use gitgrs_remote::FetchOptions;
use gix::bstr::ByteSlice;
use pretty_assertions::assert_eq;

impl Pair {
    fn compare_records_of(&self, refspecs: &[&str]) {
        self.git(&["config", "--unset-all", "remote.origin.fetch"]);
        for refspec in refspecs {
            self.git(&["config", "--add", "remote.origin.fetch", refspec]);
        }
        self.fetch(FetchOptions::default(), &["origin"]);
        assert_eq!(
            self.ours.read(".git/FETCH_HEAD").to_str_lossy(),
            self.theirs.read(".git/FETCH_HEAD").to_str_lossy(),
            "{refspecs:?}",
        );
    }
}

/// A branch that follows nothing merges the ref of the first refspec, unless that
/// refspec is a pattern or leaves something out.
#[test]
fn the_ref_to_merge_is_recorded_as_git_records_it() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "side"]);
    let all = "+refs/heads/*:refs/remotes/origin/*";
    let main = "refs/heads/main:refs/remotes/origin/main";
    let side = "refs/heads/side:refs/remotes/origin/side";
    let without_side = "^refs/heads/side";
    let lists = [
        [all, side],
        [main, side],
        [side, main],
        [side, all],
        [without_side, all],
        [without_side, main],
    ];
    let pair = Pair::of(&source);
    for list in &lists {
        pair.compare_records_of(list);
    }
    pair.git(&["config", "branch.main.merge", "refs/heads/main"]);
    for remote in ["elsewhere", "origin"] {
        pair.git(&["config", "branch.main.remote", remote]);
        for list in &lists {
            pair.compare_records_of(list);
        }
    }
}

/// The file names what is neither a branch nor a tag by its whole name, and gives
/// no name to `HEAD`.
#[test]
fn a_ref_of_another_kind_is_recorded_as_git_records_it() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["notes", "add", "-m", "a note"]);
    let pair = Pair::of(&source);
    for refspec in [
        "refs/notes/*:refs/notes/*",
        "refs/notes/commits:refs/notes/commits",
        "HEAD:refs/remotes/origin/current",
    ] {
        pair.compare_records_of(&[refspec]);
    }
}

/// `git pull` merges the one line of the file that is not marked.
#[test]
fn the_upstream_of_the_current_branch_is_recorded_for_a_merge() {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "a"]);
    source.git(["branch", "z"]);
    let pair = Pair::of(&source);
    pair.git(&["config", "branch.main.remote", "origin"]);
    pair.git(&["config", "branch.main.merge", "refs/heads/z"]);
    pair.fetch(FetchOptions::default(), &[]);
    let record = pair.ours.read(".git/FETCH_HEAD");
    assert_eq!(record, pair.theirs.read(".git/FETCH_HEAD"));
    assert!(record.contains_str("\t\tbranch 'z' of "));
    pair.git(&["config", "branch.main.remote", "elsewhere"]);
    pair.fetch(FetchOptions::default(), &["origin"]);
    let record = pair.ours.read(".git/FETCH_HEAD");
    assert_eq!(record, pair.theirs.read(".git/FETCH_HEAD"));
}
