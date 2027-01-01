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

const ALL: &str = "+refs/heads/*:refs/remotes/origin/*";
const SIDE: &str = "refs/heads/side:refs/remotes/origin/side";

/// A repository with several branches, a tag and a note.
fn diverse_source() -> Fixture {
    let source = Fixture::new();
    source.commit_file("file", "1", "one");
    source.git(["branch", "side"]);
    source.git(["branch", "z"]);
    source.commit_file("file", "2", "two");
    source.git(["tag", "v1"]);
    source.git(["notes", "add", "-m", "a note"]);
    source
}

impl Pair {
    /// Let the current branch follow these refs of `origin`.
    fn follow(&self, names: &[&str]) {
        self.git(&["config", "branch.main.remote", "origin"]);
        let merge = "branch.main.merge";
        for fixture in [&self.ours, &self.theirs] {
            fixture.try_git_in(fixture.path(), ["config", "--unset-all", merge]);
        }
        for name in names {
            self.git(&["config", "--add", merge, name]);
        }
    }

    /// The names that the record gives the refs to merge.
    fn to_merge(&self) -> Vec<String> {
        let record = self
            .ours
            .read(".git/FETCH_HEAD")
            .to_str_lossy()
            .into_owned();
        let for_merge = record.lines().filter_map(|line| line.split_once("\t\t"));
        for_merge
            .map(|(_, text)| match text.rsplit_once(" of ") {
                Some((name, _)) => name.to_owned(),
                None => "HEAD".to_owned(),
            })
            .collect()
    }
}

#[test]
fn a_branch_that_follows_several_refs_merges_them_all() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    for (names, expected) in [
        (
            ["refs/heads/z", "refs/heads/side"],
            vec!["branch 'side'", "branch 'z'"],
        ),
        (["refs/heads/z", "refs/heads/gone"], vec!["branch 'z'"]),
        (["refs/heads/z", "refs/heads/z"], vec!["branch 'z'"]),
    ] {
        pair.follow(&names);
        pair.compare_records_of(&[ALL]);
        assert_eq!(pair.to_merge(), expected, "{names:?}");
    }
}

#[test]
fn a_branch_follows_the_last_of_several_remotes() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    pair.follow(&["refs/heads/z"]);
    for (remote, expected) in [("elsewhere", vec![]), ("origin", vec!["branch 'z'"])] {
        pair.git(&["config", "--add", "branch.main.remote", remote]);
        pair.compare_records_of(&[ALL]);
        assert_eq!(pair.to_merge(), expected);
    }
}

#[test]
fn a_branch_can_follow_a_ref_by_its_short_name() {
    let source = diverse_source();
    // The branch is among the fetched refs, and the tag is not.
    source.git(["tag", "side"]);
    let pair = Pair::of(&source);
    for name in ["side", "heads/side"] {
        pair.follow(&[name]);
        pair.compare_records_of(&[ALL]);
        assert_eq!(pair.to_merge(), ["branch 'side'"], "{name}");
    }
}

/// The ref is fetched although it gets no name here.
#[test]
fn what_the_current_branch_follows_is_fetched_without_a_refspec_for_it() {
    for (name, refspec, expected) in [
        ("refs/tags/v1", ALL, "tag 'v1'"),
        ("refs/notes/commits", ALL, "'refs/notes/commits'"),
        ("refs/heads/z", SIDE, "branch 'z'"),
        ("HEAD", SIDE, "HEAD"),
    ] {
        let source = diverse_source();
        let pair = Pair::of(&source);
        source.commit_file("file", "3", "three");
        source.git(["branch", "--force", "z"]);
        source.git(["tag", "--force", "v1"]);
        source.git(["notes", "append", "-m", "another note"]);
        pair.follow(&[name]);
        pair.compare_records_of(&[refspec]);
        assert_eq!(pair.to_merge(), [expected]);
        pair.ours.git(["cat-file", "-e", "FETCH_HEAD^{tree}"]);
    }
}

/// None of these is the name of a ref, and a refspec can be made of each.
#[test]
fn only_the_name_of_a_ref_is_fetched_for_the_current_branch() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    for name in [
        "refs/heads/z:refs/heads/new",
        "refs/heads/*",
        "^refs/heads/z",
    ] {
        pair.follow(&[name]);
        pair.compare_records_of(&[SIDE]);
        assert_eq!(pair.to_merge(), [""; 0], "{name}");
    }
}

#[test]
fn a_ref_that_a_refspec_leaves_out_is_not_merged() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    pair.follow(&["refs/heads/z"]);
    pair.compare_records_of(&["^refs/heads/z", ALL]);
    assert_eq!(pair.to_merge(), [""; 0]);
}

/// git takes no notice of `branch.<name>.merge` without `branch.<name>.remote`.
#[test]
fn a_branch_without_a_remote_follows_nothing() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    pair.git(&["config", "branch.main.merge", "refs/heads/z"]);
    for (refspecs, expected) in [
        (vec![SIDE, ALL], vec!["branch 'side'"]),
        (vec![ALL], vec![]),
    ] {
        pair.compare_records_of(&refspecs);
        assert_eq!(pair.to_merge(), expected, "{refspecs:?}");
    }
}

#[test]
fn a_short_name_in_a_refspec_means_a_tag_rather_than_a_branch() {
    let source = diverse_source();
    source.git(["tag", "side"]);
    let pair = Pair::of(&source);
    for (refspecs, expected) in [
        (vec!["side"], "tag 'side'"),
        (vec!["side", ALL], "tag 'side'"),
        (vec!["heads/side"], "branch 'side'"),
        (vec!["z"], "branch 'z'"),
    ] {
        pair.compare_records_of(&refspecs);
        assert_eq!(pair.to_merge(), [expected], "{refspecs:?}");
    }
    pair.follow(&["refs/heads/side"]);
    pair.compare_records_of(&["side"]);
    assert_eq!(pair.to_merge(), ["branch 'side'"]);
}

#[test]
fn a_remote_without_a_refspec_gives_what_the_current_branch_follows_or_else_its_head() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    pair.git(&["config", "--unset-all", "remote.origin.fetch"]);
    let compare = |expected: &str| {
        pair.fetch(FetchOptions::default(), &["origin"]);
        let [ours, theirs] = [&pair.ours, &pair.theirs].map(|fixture| {
            let record = fixture.read(".git/FETCH_HEAD");
            record.to_str_lossy().into_owned()
        });
        assert_eq!(ours, theirs);
        assert_eq!(pair.to_merge(), [expected]);
    };
    compare("HEAD");
    pair.follow(&["refs/heads/z"]);
    compare("branch 'z'");
    pair.git(&["config", "branch.main.remote", "elsewhere"]);
    compare("HEAD");
}

/// Without a current branch, nothing says what to merge but the refspecs.
#[test]
fn a_detached_head_follows_nothing() {
    let source = diverse_source();
    let pair = Pair::of(&source);
    pair.follow(&["refs/heads/z"]);
    pair.git(&["checkout", "--quiet", "--detach", "origin/main"]);
    for (refspecs, expected) in [
        (vec![SIDE, ALL], vec!["branch 'side'"]),
        (vec![ALL], vec![]),
    ] {
        pair.compare_records_of(&refspecs);
        assert_eq!(pair.to_merge(), expected, "{refspecs:?}");
    }
}
