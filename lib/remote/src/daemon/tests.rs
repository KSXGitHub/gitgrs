use super::daemon_path;
use crate::RemoteUrl;
use pretty_assertions::assert_eq;

#[test]
fn every_path_starts_with_a_slash() {
    for path in ["/repository", "/~user/repository"] {
        let url = RemoteUrl::parse(format!("git://host{path}")).expect("a URL");
        assert_eq!(daemon_path(&url), path);
    }
}
