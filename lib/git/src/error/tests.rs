use crate::{GitError, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::error::Error;

/// Where the library says in its own rendering that an error arose.
const SOURCE_LOCATION: &str = ".rs:";

#[test]
fn an_error_tells_each_of_its_causes_once_on_one_line() {
    let fixture = Fixture::new();
    fixture.write(".git/config", "[core");
    let error = Repository::open(fixture.path()).unwrap_err();
    let GitError::Library(library) = &error else {
        panic!("{error:?}");
    };
    let text = error.to_string();
    assert!(text.starts_with(&library.to_string()), "{text:?}");
    let mut cause = library.source();
    let mut count = 0;
    while let Some(next) = cause {
        let message = next.to_string();
        let is_class = message == "Validation";
        let expected = usize::from(!is_class);
        assert_eq!(
            text.matches(&message).count(),
            expected,
            "{message:?} in {text:?}",
        );
        count += expected;
        cause = next.source();
    }
    assert!(count > 0, "{text:?}");
    assert!(
        !text.contains('\n') && !text.contains(SOURCE_LOCATION),
        "{text:?}",
    );
}

#[test]
fn an_error_does_not_show_its_class() {
    let fixture = Fixture::empty_directory();
    let error = Repository::discover(fixture.path())
        .unwrap_err()
        .to_string();
    assert!(error.ends_with("or in any of its parents"), "{error:?}");
}
