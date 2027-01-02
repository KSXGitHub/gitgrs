use crate::{CommitId, GitResult, Message, Repository};
use bstr::BString;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, str::FromStr};

fn id(hex: &str) -> CommitId {
    gix::ObjectId::from_str(hex).expect("an id").into()
}

fn open(fixture: &Fixture) -> Repository {
    Repository::open(fixture.path()).expect("open the repository")
}

fn message(subject: &str, body: &str) -> Message {
    Message {
        subject: subject.to_owned(),
        body: body.to_owned(),
    }
}

#[test]
fn a_message_is_split_after_its_first_paragraph() {
    let read = |text: &str| Message::read(text.as_bytes(), None);
    assert_eq!(
        read("subject\n\nbody\n\nmore\n"),
        message("subject", "body\n\nmore"),
    );
    assert_eq!(read("one\r\ntwo \n\nbody"), message("one two", "body"));
    assert_eq!(read(" \nsubject\n \nbody"), message("subject", "body"));
    assert_eq!(read("subject\n"), message("subject", ""));
    assert_eq!(read("subject"), message("subject", ""));
    assert_eq!(read(""), message("", ""));
}

#[test]
fn blank_lines_around_a_message_are_dropped_but_not_an_indent() {
    let read = Message::read(b"\n\nsubject  \r\n\r\n\n  indented\r\n\n", None);
    assert_eq!(read, message("subject", "  indented"));
}

#[test]
fn a_commit_is_read_in_full() {
    let fixture = Fixture::new();
    let first = fixture.commit("first");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    let side = fixture.commit("side");
    fixture.git(["switch", "--quiet", "main"]);
    let main = fixture.commit("main");
    fixture.git(["merge", "--quiet", "--no-ff", "-m", "merge\n\nboth", "side"]);
    let merge = id(&fixture.git(["rev-parse", "HEAD"]));
    let commit = open(&fixture).commit(merge).expect("read the commit");
    assert_eq!(commit.id, merge);
    assert_eq!(commit.parents, [id(&main), id(&side)]);
    assert_eq!(commit.message, message("merge", "both"));
    assert_eq!(
        commit.author.identity.to_string(),
        "A U Thor <author@example.com>",
    );
    assert_eq!(commit.committer.timestamp.offset_seconds, 25_200);
    assert_eq!(commit.encoding, None);
    assert_eq!(
        commit.tree.to_string(),
        fixture.git(["rev-parse", "HEAD^{tree}"]),
    );
    let root = open(&fixture).commit(id(&first)).expect("read the commit");
    assert_eq!(root.parents, []);
}

#[test]
fn a_commit_in_another_encoding_becomes_text() {
    let fixture = Fixture::new();
    fixture.git(["config", "i18n.commitEncoding", "ISO-8859-1"]);
    fixture.write("message", b"caf\xe9\n");
    fixture.git(["commit", "--quiet", "--allow-empty", "--file", "message"]);
    let head = id(&fixture.git(["rev-parse", "HEAD"]));
    let commit = open(&fixture).commit(head).expect("read the commit");
    assert_eq!(commit.message.subject, "café");
    assert_eq!(commit.encoding, Some(BString::from("ISO-8859-1")));
}

/// Git itself never writes such a commit, but other tools did.
#[test]
fn a_name_without_an_encoding_becomes_text() {
    let fixture = Fixture::new();
    fixture.commit("first");
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    let mut raw = format!("tree {tree}\nauthor ").into_bytes();
    raw.extend(b"Andr\xe9 <a@example.com> 1 +0000\ncommitter C <c@example.com>\n\nx\n");
    fs::write(fixture.join("raw"), raw).expect("write the file");
    let written = ["hash-object", "-t", "commit", "--literally", "-w", "raw"];
    let commit = open(&fixture)
        .commit(id(&fixture.git(written)))
        .expect("read the commit");
    assert_eq!(commit.author.identity.name, "André");
    assert_eq!(commit.author.timestamp.seconds, 1);
    assert_eq!(commit.committer.timestamp.seconds, 0);
}

#[test]
fn a_revision_resolves_to_the_commit_it_names() {
    let fixture = Fixture::new();
    let first = id(&fixture.commit("first"));
    let second = id(&fixture.commit("second"));
    fixture.git(["tag", "--annotate", "v1", "-m", "release"]);
    let repository = open(&fixture);
    let resolve = |revision: &str| -> GitResult<CommitId> { repository.resolve(revision.into()) };
    let short = second.abbreviated().to_string();
    for revision in ["HEAD", "main", "v1", "@", short.as_str()] {
        assert_eq!(resolve(revision).expect("it exists"), second, "{revision}");
    }
    assert_eq!(resolve("v1~1").expect("it exists"), first);
    assert!(resolve("absent").is_err());
    assert!(resolve("HEAD^{tree}").is_err());
}

/// One handle has to notice by itself that the clone is deepened.
#[test]
fn the_history_of_a_shallow_clone_ends_where_git_ends_it() {
    let source = Fixture::new();
    source.commit("first");
    source.git(["switch", "--quiet", "--create", "side"]);
    source.commit("side");
    source.git(["switch", "--quiet", "main"]);
    source.commit("main");
    source.git(["merge", "--quiet", "--no-ff", "-m", "merge", "side"]);
    source.commit("last");
    let clone = Fixture::empty_directory();
    let address = format!("file://{}", source.path().display());
    clone.git(["clone", "--quiet", "--depth=1", &address, "."]);
    let repository = open(&clone);
    for (fetch, count) in [("--depth=1", 1), ("--deepen=1", 2), ("--unshallow", 5)] {
        clone.git(["fetch", "--quiet", fetch]);
        let log = clone.git(["log", "--format=%H %P"]);
        assert_eq!(log.lines().count(), count, "{fetch}");
        for line in log.lines() {
            let mut ids = line.split_whitespace().map(id);
            let commit = repository.commit(ids.next().expect("a commit"));
            let parents = commit.expect("read the commit").parents;
            assert_eq!(parents, Vec::from_iter(ids), "{fetch}: {line}");
        }
        let boundary = repository.refs().expect("read the refs").boundary;
        let cut = clone.git(["rev-list", "--max-parents=0", "HEAD"]);
        let cut = cut.lines().map(id).filter(|_| fetch != "--unshallow");
        assert_eq!(boundary, cut.collect(), "{fetch}");
    }
}

/// All of its bytes are ASCII. Git would drop the first one from the start of a name.
#[test]
fn a_name_in_iso_2022_jp_becomes_text() {
    let fixture = Fixture::new();
    fixture.git(["config", "i18n.commitEncoding", "ISO-2022-JP"]);
    fixture.git([
        "-c",
        "user.name=Kim \x1b$B4A;z\x1b(B",
        "commit",
        "--quiet",
        "--allow-empty",
        "--message=x",
    ]);
    let head = id(&fixture.git(["rev-parse", "HEAD"]));
    let commit = open(&fixture).commit(head).expect("read the commit");
    assert_eq!(commit.author.identity.name, "Kim 漢字");
}

#[test]
fn the_files_of_a_commit_are_known_if_the_rest_is_not() {
    let fixture = Fixture::new();
    fixture.commit_file("one", "1\n", "Begin");
    let tree = fixture.git(["rev-parse", "HEAD^{tree}"]);
    let odd = id(&fixture.write_commit(format!("tree {tree}\nnonsense\n\nBegin\n")));
    let repository = open(&fixture);
    repository.commit(odd).expect_err("a line makes no sense");
    let found = repository.tree_of(odd).expect("read the tree");
    assert_eq!(found.to_string(), tree);
}
