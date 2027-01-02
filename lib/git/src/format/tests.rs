use super::UnsupportedFormat;
use crate::Repository;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Open a repository with a version and an extension, as the configuration has it.
fn open(version: &str, extension: &str) -> Result<(), String> {
    let fixture = Fixture::new();
    // git refuses to set one of the keys without the other.
    let config = format!("[core]\nrepositoryFormatVersion={version}\n[extensions]\n{extension}\n");
    fixture.write(".git/config", config);
    match Repository::discover(fixture.path()) {
        Ok(_) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

#[test]
fn a_repository_with_an_unknown_extension_is_refused_as_by_git() {
    let refusal = "the repository uses the extension somethingnew, which is not supported";
    assert_eq!(open("1", "somethingNew=true"), Err(refusal.to_owned()));
    for (version, extension) in [
        ("0", "somethingNew=true"),
        ("0", "worktreeConfig=true"),
        ("1", "worktreeConfig=true"),
        ("1", "noop=1"),
        ("1", "partialClone=origin"),
        ("1", "objectFormat=sha1"),
        ("1", "refStorage=files"),
    ] {
        assert_eq!(open(version, extension), Ok(()), "{version} {extension}");
    }
}

#[test]
fn a_later_format_is_refused_as_by_git() {
    let refusal = open("2", "noop=1").expect_err("the version is not known");
    assert!(refusal.contains("repository format version"), "{refusal}");
}

/// Such a repository has a `HEAD` that leads nowhere, so that it would look empty.
#[test]
fn refs_that_are_not_in_files_are_refused() {
    let refusal = UnsupportedFormat::RefStorage("reftable".into()).to_string();
    assert_eq!(open("1", "refStorage=reftable"), Err(refusal));
}
