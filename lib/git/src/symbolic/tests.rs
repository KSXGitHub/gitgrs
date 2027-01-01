use super::{mend_symbolic_ref, pointer_to};
use crate::{GitError, RefName, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

const TARGET: &[u8] = b"refs/remotes/origin/caf\xE9";

#[test]
fn a_reference_is_written_or_the_failure_names_its_file() {
    let fixture = Fixture::new();
    let repository = Repository::open(fixture.path()).unwrap();
    let path = fixture.path().join(".git/refs/remotes/origin/HEAD");
    let name = RefName::new("refs/remotes/origin/HEAD").unwrap();
    let target = RefName::new(TARGET).unwrap();
    let mend = || mend_symbolic_ref(&repository.local(), &name, &target);

    fs::create_dir_all(path.join("in the way")).unwrap();
    let Err(GitError::File { path: failed, .. }) = mend() else {
        panic!("a directory was replaced");
    };
    assert_eq!(failed.canonicalize().unwrap(), path);

    fs::remove_dir_all(&path).unwrap();
    mend().unwrap();
    assert_eq!(fs::read(&path).unwrap(), pointer_to(&target));
    // No lock is left behind.
    mend().unwrap();
}
