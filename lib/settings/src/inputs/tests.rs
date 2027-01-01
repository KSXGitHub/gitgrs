use super::{Inputs, LIMIT, remember_input};
use pretty_assertions::assert_eq;

#[test]
fn the_newest_input_is_last_and_there_once() {
    let mut inputs = Inputs::default();
    for input in ["a", "b", "a"] {
        inputs.remember("one".to_owned(), input);
    }
    inputs.remember("two".to_owned(), "c");
    assert_eq!(inputs.of("one"), ["b", "a"]);
    assert_eq!(inputs.of("two"), ["c"]);
    assert!(inputs.of("three").is_empty());
}

#[test]
fn the_oldest_of_too_many_is_forgotten() {
    let mut inputs: Vec<_> = (0..LIMIT).map(|number| number.to_string()).collect();
    remember_input(&mut inputs, "new");
    assert_eq!(inputs.len(), LIMIT);
    assert_eq!(
        (inputs[0].as_str(), inputs[LIMIT - 1].as_str()),
        ("1", "new"),
    );
}
