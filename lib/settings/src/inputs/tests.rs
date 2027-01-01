use super::{Inputs, LIMIT, latest_inputs};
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
    let inputs: Vec<_> = (0..=LIMIT).map(|number| number.to_string()).collect();
    let latest = latest_inputs(inputs.iter().map(String::as_str));
    assert_eq!(latest, inputs[1..]);
}
