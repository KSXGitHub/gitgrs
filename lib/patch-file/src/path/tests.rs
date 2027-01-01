use super::quoted;
use gitgrs_git::RepoPath;
use pretty_assertions::assert_eq;

fn check(path: &[u8], expected: &str) {
    assert_eq!(quoted("a/", &RepoPath::from(path)), expected);
}

#[test]
fn an_ordinary_path_stays_as_it_is() {
    check(b"src/a file.rs", "a/src/a file.rs");
}

#[test]
fn a_path_that_could_be_misread_is_in_quotes() {
    check(b"a\"b\\c", r#""a/a\"b\\c""#);
    check(b"tab\there\nnew", r#""a/tab\there\nnew""#);
    check("é".as_bytes(), r#""a/\303\251""#);
    check(b"\xff\x01", r#""a/\377\001""#);
}
