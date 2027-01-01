use crate::{Block, Hunk, LineRange, group};
use pretty_assertions::assert_eq;
use std::ops::Range;

/// Each block replaces some lines of the old text by some of the new one.
fn hunks(blocks: &[(Range<u32>, Range<u32>)], context: u32) -> Vec<Hunk> {
    let block = |(old, new): &(Range<u32>, Range<u32>)| Block {
        old: old.clone().into(),
        new: new.clone().into(),
    };
    let blocks: Vec<_> = blocks.iter().map(block).collect();
    group(&blocks, 20, context)
}

fn hunk(old: Range<u32>, new: Range<u32>, blocks: Range<usize>) -> Hunk {
    Hunk {
        old: LineRange::from(old),
        new: LineRange::from(new),
        blocks,
        heading: String::new(),
    }
}

#[test]
fn blocks_share_a_hunk_if_their_context_touches() {
    let blocks = [(4..5, 4..4), (11..12, 10..13), (18..18, 19..20)];
    assert_eq!(hunks(&blocks, 3), [hunk(1..20, 1..22, 0..3)]);
    assert_eq!(
        hunks(&blocks, 2),
        [
            hunk(2..7, 2..6, 0..1),
            hunk(9..14, 8..15, 1..2),
            hunk(16..20, 17..22, 2..3),
        ],
    );
    assert_eq!(hunks(&[], 3), []);
}
