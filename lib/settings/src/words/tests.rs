use super::PersonalWords;

fn known(added: &str, word: &str) -> bool {
    let mut words = PersonalWords::default();
    words.add(added);
    words.contains(word)
}

#[test]
fn a_word_that_was_added_is_known_in_its_usual_forms() {
    for (added, word) in [
        ("rebase", "rebase"),
        ("rebase", "Rebase"),
        ("rebase", "rebase's"),
        ("Gitg", "Gitg’s"),
        ("y’all", "y'all"),
    ] {
        assert!(known(added, word), "{added} {word}");
    }
    for (added, word) in [("Gitg", "gitg"), ("rebase", "rebased"), ("rebase", "'s")] {
        assert!(!known(added, word), "{added} {word}");
    }
    assert!(!PersonalWords::default().contains("rebase"));
}
