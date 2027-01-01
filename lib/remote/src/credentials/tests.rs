use super::{Credential, Credentials, NoPrompt, Secret};
use pretty_assertions::assert_eq;

fn credential(password: &str) -> Credential {
    Credential {
        user: "someone".to_owned(),
        password: Secret::new(password),
    }
}

#[test]
fn a_secret_is_not_part_of_what_is_shown() {
    let credentials = Credentials::new(NoPrompt);
    credentials.remember("https://host", credential("hunter2"));
    let shown = format!("{:?} {credentials:?}", credential("hunter2"));
    assert!(shown.contains("someone"), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[test]
fn a_clone_remembers_and_forgets_along_with_the_original() {
    let credentials = Credentials::new(NoPrompt);
    let clone = credentials.clone();
    credentials.remember("https://host", credential("one"));
    credentials.remember("https://host", credential("two"));
    let known = clone.recall("https://host").expect("a password");
    assert_eq!(known.password.expose(), "two");
    assert!(clone.recall("https://other").is_none());
    clone.forget("https://host");
    assert!(credentials.recall("https://host").is_none());
}
