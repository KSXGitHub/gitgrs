use super::{LIMIT, Messages};

#[test]
fn the_rest_takes_up_no_memory() {
    let mut messages = Messages::default();
    for _ in 0..100 {
        messages.add(&[b'x'; LIMIT / 10]);
    }
    assert!(messages.0.len() <= LIMIT + 1);
}
