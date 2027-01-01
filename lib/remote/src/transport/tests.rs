use super::{ChosenBy, check_allowed};
use crate::{RemoteError, RemoteUrl};
use gitgrs_fixture::Fixture;

/// Whether a URL is allowed if the user chose it, and if a repository did.
fn allowed(config: &[&str], url: &str) -> (bool, bool) {
    let fixture = Fixture::new();
    for setting in config {
        let (key, value) = setting.split_once('=').expect("a setting");
        fixture.git(["config", key, value]);
    }
    let repository = gitgrs_git::Repository::open(fixture.path()).expect("a repository");
    let url = RemoteUrl::parse(url).expect("a URL");
    let is_allowed = |chosen_by| {
        let outcome = check_allowed(&repository.local(), &url, chosen_by);
        assert!(
            matches!(outcome, Ok(()) | Err(RemoteError::ForbiddenScheme { .. })),
            "{outcome:?}",
        );
        outcome.is_ok()
    };
    (is_allowed(ChosenBy::User), is_allowed(ChosenBy::Repository))
}

#[test]
fn a_repository_cannot_choose_a_local_path_unless_the_configuration_allows_it() {
    assert_eq!(allowed(&[], "/path"), (true, false));
    assert_eq!(allowed(&[], "https://host/path"), (true, true));
    let always = ["protocol.file.allow=always"];
    assert_eq!(allowed(&always, "/path"), (true, true));
}

#[test]
fn the_configuration_decides_which_schemes_are_used() {
    let user = ["protocol.https.allow=user"];
    assert_eq!(allowed(&user, "https://host/path"), (true, false));
    let never = ["protocol.https.allow=never"];
    assert_eq!(allowed(&never, "https://host/path"), (false, false));
    assert_eq!(allowed(&never, "ssh://host/path"), (true, true));
    let only_ssh = ["protocol.allow=never", "protocol.ssh.allow=always"];
    assert_eq!(allowed(&only_ssh, "https://host/path"), (false, false));
    assert_eq!(allowed(&only_ssh, "ssh://host/path"), (true, true));
}
