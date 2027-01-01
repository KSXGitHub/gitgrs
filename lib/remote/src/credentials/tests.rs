use super::{Credential, Credentials, NoPrompt, PasswordAnswer, Secret};
use pretty_assertions::assert_eq;

fn answer(password: &str) -> PasswordAnswer {
    PasswordAnswer {
        credential: Credential {
            user: "someone".to_owned(),
            password: Secret::new(password),
        },
        is_remembered: true,
    }
}

#[test]
fn a_secret_is_not_part_of_what_is_shown() {
    let credentials = Credentials::new(NoPrompt);
    credentials.keep("https://host".to_owned(), answer("hunter2"));
    let shown = format!("{:?} {credentials:?}", answer("hunter2"));
    assert!(shown.contains("someone"), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
}

#[test]
fn a_clone_remembers_and_forgets_along_with_the_original() {
    let credentials = Credentials::new(NoPrompt);
    let clone = credentials.clone();
    credentials.keep("https://host".to_owned(), answer("one"));
    credentials.keep("https://host".to_owned(), answer("two"));
    let known = clone.recall("https://host").expect("a password");
    assert_eq!(known.password.expose(), "two");
    assert!(clone.recall("https://other").is_none());
    clone.forget("https://host");
    assert!(credentials.recall("https://host").is_none());
}
