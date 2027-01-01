use super::Recall;
use pretty_assertions::assert_eq;

#[test]
fn what_was_being_written_comes_back_after_the_newest_message() {
    let mut recall = Recall::new(vec!["new".to_owned(), "old".to_owned()]);
    let mut text = "unfinished".to_owned();
    assert!(recall.has_older() && !recall.has_newer());
    let mut seen = Vec::new();
    for _ in 0..3 {
        recall.show_older(&mut text);
        seen.push(text.clone());
    }
    assert_eq!(seen, ["new", "old", "old"]);
    assert!(!recall.has_older() && recall.has_newer());
    recall.show_newer(&mut text);
    assert_eq!(text, "new");
    recall.show_newer(&mut text);
    assert_eq!(text, "unfinished");
    assert!(!recall.has_newer());
    recall.show_newer(&mut text);
    assert_eq!(text, "unfinished");
}
