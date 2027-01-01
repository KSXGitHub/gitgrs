use crate::{Rows, ScrollBar, Thumb, Viewport, block_at, start_of};
use pretty_assertions::assert_eq;
use proptest::prelude::*;

const SCREEN: Viewport = Viewport {
    top: 45,
    height: 30,
};
const ROWS: Rows = Rows {
    count: 10,
    height: 20,
};

#[test]
fn rows_cut_by_an_edge_of_the_screen_are_visible() {
    assert_eq!(ROWS.visible(SCREEN), 2..4);
}

#[test]
fn rows_that_only_touch_an_edge_of_the_screen_are_not_visible() {
    assert_eq!(
        ROWS.visible(Viewport {
            top: 40,
            height: 20
        }),
        2..3,
    );
}

#[test]
fn the_visible_rows_end_with_the_list() {
    assert_eq!(
        ROWS.visible(Viewport {
            top: 190,
            height: 500
        }),
        9..10,
    );
    assert_eq!(
        ROWS.visible(Viewport {
            top: 500,
            height: 500
        }),
        10..10,
    );
}

#[test]
fn nothing_is_visible_without_a_height() {
    assert_eq!(Rows { height: 0, ..ROWS }.visible(SCREEN), 0..0);
    assert_eq!(
        ROWS.visible(Viewport {
            height: 0,
            ..SCREEN
        }),
        0..0,
    );
}

#[test]
fn a_list_too_tall_for_the_type_is_as_tall_as_the_type_allows() {
    assert_eq!(ROWS.total_height(), 200);
    assert_eq!(
        Rows {
            count: usize::MAX,
            height: 20
        }
        .total_height(),
        u64::MAX,
    );
}

#[test]
fn a_viewport_stays_within_its_content() {
    let at = |top| Viewport { top, ..SCREEN };
    assert_eq!(at(45).within(100), at(45));
    assert_eq!(at(95).within(100), at(70));
    assert_eq!(at(95).within(10), at(0));
}

#[test]
fn revealing_scrolls_as_little_as_it_can() {
    let at = |top| Viewport { top, ..SCREEN };
    assert_eq!(SCREEN.reveal(50..60), at(45));
    assert_eq!(SCREEN.reveal(20..40), at(20));
    assert_eq!(SCREEN.reveal(80..100), at(70));
    assert_eq!(SCREEN.reveal(40..140), at(40));
    assert_eq!(SCREEN.reveal(50..150), at(50));
}

const BAR: ScrollBar = ScrollBar {
    track: 100,
    content: 1000,
    shortest_thumb: 20,
};

fn thumb(top: u64, height: u64) -> Option<Thumb> {
    BAR.thumb(Viewport { top, height })
}

#[test]
fn the_thumb_shows_which_part_is_on_screen() {
    assert_eq!(
        thumb(0, 500),
        Some(Thumb {
            start: 0,
            length: 50
        }),
    );
    assert_eq!(
        thumb(250, 500),
        Some(Thumb {
            start: 25,
            length: 50
        }),
    );
    assert_eq!(
        thumb(500, 500),
        Some(Thumb {
            start: 50,
            length: 50
        }),
    );
    assert_eq!(
        thumb(900, 500),
        Some(Thumb {
            start: 50,
            length: 50
        }),
    );
}

#[test]
fn the_thumb_does_not_shrink_below_its_shortest_length() {
    assert_eq!(
        thumb(990, 10),
        Some(Thumb {
            start: 80,
            length: 20
        }),
    );
    let short = ScrollBar { track: 15, ..BAR };
    let all = Thumb {
        start: 0,
        length: 15,
    };
    assert_eq!(
        short.thumb(Viewport {
            top: 500,
            height: 10
        }),
        Some(all),
    );
}

#[test]
fn there_is_no_thumb_where_everything_is_on_screen() {
    assert_eq!(thumb(0, 1000), None);
}

#[test]
fn dragging_the_thumb_scrolls_in_proportion() {
    let view = Viewport {
        top: 7,
        height: 500,
    };
    let tops = [0, 10, 25, 50, 60].map(|start| BAR.drag(view, start).top);
    assert_eq!(tops, [0, 100, 250, 500, 500]);
    assert_eq!(ScrollBar { content: 10, ..BAR }.drag(view, 60).top, 0);
}

#[test]
fn a_thumb_without_room_to_move_leaves_the_content_at_its_start() {
    let bar = ScrollBar { track: 15, ..BAR };
    let view = Viewport { top: 7, height: 10 };
    assert_eq!(bar.drag(view, 0).top, 0);
}

#[test]
fn a_block_covers_the_pixels_before_its_end() {
    let ends = [10, 10, 30];
    let blocks = [0, 9, 10, 29, 30, 99].map(|pixel| block_at(&ends, pixel));
    assert_eq!(blocks, [0, 0, 2, 2, 3, 3]);
    assert_eq!(block_at(&[], 0), 0);
}

#[test]
fn a_block_starts_where_the_one_before_it_ends() {
    let ends = [10, 10, 30];
    let starts = [0, 1, 2, 3, 4].map(|block| start_of(&ends, block));
    assert_eq!(starts, [0, 10, 10, 30, 0]);
    assert_eq!(start_of(&[], 0), 0);
}

proptest! {
    /// Where the thumb is drawn, dragging it by nothing leaves the content where it was,
    /// to within the pixels that one step of the thumb stands for.
    #[test]
    fn dragging_undoes_drawing(content in 1001_u64..100_000, top in 0_u64..100_000) {
        let bar = ScrollBar { track: 300, content, shortest_thumb: 20 };
        let view = Viewport { top, height: 1000 }.within(content);
        let thumb = bar.thumb(view).expect("not all of it fits");
        let step = content / 280 + 1;
        prop_assert!(bar.drag(view, thumb.start).top.abs_diff(view.top) <= step);
    }
}
