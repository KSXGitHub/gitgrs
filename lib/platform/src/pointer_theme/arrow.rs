use xcursor::parser::Image;

#[cfg(test)]
mod tests;

/// An arrow that points up and to the left, with `#` for black and `.` for white.
const ROWS: [&[u8; 11]; 16] = [
    b"##         ",
    b"#.#        ",
    b"#..#       ",
    b"#...#      ",
    b"#....#     ",
    b"#.....#    ",
    b"#......#   ",
    b"#.......#  ",
    b"#........# ",
    b"#.........#",
    b"#......####",
    b"#..##...#  ",
    b"#.#  #..#  ",
    b"##   #...# ",
    b"#     #..# ",
    b"       ##  ",
];

/// The shape of the pointer where there is no theme.
pub(crate) fn arrow() -> Image {
    let pixels = ROWS.into_iter().flatten().flat_map(|pixel| match pixel {
        b'#' => [0, 0, 0, u8::MAX],
        b'.' => [u8::MAX; 4],
        _ => [0; 4],
    });
    Image {
        size: 24,
        width: 11,
        height: 16,
        xhot: 0,
        yhot: 0,
        delay: 0,
        pixels_rgba: pixels.collect(),
        pixels_argb: Vec::new(),
    }
}
