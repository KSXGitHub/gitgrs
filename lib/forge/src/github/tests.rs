use super::interface;
use crate::Place;
use pretty_assertions::assert_eq;

#[test]
fn github_answers_programs_at_a_host_of_its_own() {
    let origin = |host| {
        let place = Place::new(true, host, None, "a/b").expect("a repository");
        let (origin, root) = interface(&place, "https://api.github.com");
        format!("{origin}{root}")
    };
    assert_eq!(origin("github.com"), "https://api.github.com");
    assert_eq!(origin("ssh.github.com"), "https://api.github.com");
    let enterprise = "https://github.example.com/api/v3";
    assert_eq!(origin("github.example.com"), enterprise);
}
