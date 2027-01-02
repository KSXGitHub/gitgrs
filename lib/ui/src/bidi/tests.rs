use super::{Base, Controls, Paragraph, Reordering, has_rtl, lay_out, row};
use crate::testing::Stage;
use egui::{
    Color32, ColorImage, Context, Event, FontId, Galley, Key, Modifiers, RawInput, Shape,
    epaint::{
        ClippedShape,
        text::{
            FontPriority, GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph,
            Row,
        },
    },
    pos2,
    text::{CCursor, LayoutJob, TextWrapping},
    vec2,
};
use pretty_assertions::assert_eq;
use std::sync::Arc;

/// What the letters of a row say from left to right.
fn seen(row: &Row) -> String {
    let mut glyphs: Vec<_> = row.glyphs.iter().collect();
    let left = |x: f32, width: f32| x.min(x + width);
    glyphs.sort_by(|one, other| {
        let [one, other] = [one, other].map(|glyph| left(glyph.pos.x, glyph.advance_width));
        one.total_cmp(&other)
    });
    glyphs.iter().map(|glyph| glyph.chr).collect()
}

fn job(text: &str) -> LayoutJob {
    LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(14.0), Color32::WHITE)
}

/// Lay a text out, and do something with it.
fn with_galley<Found>(job: LayoutJob, check: impl FnOnce(&Galley) -> Found) -> Found {
    let context = Context::default();
    let mut found = None;
    let mut check = Some(check);
    context
        .run_ui(RawInput::default(), |ui| {
            let galley = lay_out(ui, job.clone());
            if let Some(check) = check.take() {
                found = Some(check(&galley));
            }
        })
        .drop_without_applying_deltas();
    found.expect("it was drawn")
}

fn order(text: &str) -> String {
    with_galley(job(text), |galley| {
        let row = galley.rows.first().expect("there is a row");
        assert_eq!(row.text(), text, "its glyphs are in the order of the text");
        seen(row)
    })
}

#[test]
fn words_are_read_from_right_to_left() {
    assert_eq!(order("שלום עולם"), "םלוע םולש");
    assert_eq!(order("مرحبا بالعالم"), "ملاعلاب ابحرم");
}

#[test]
fn numbers_and_other_letters_keep_their_direction() {
    assert_eq!(order("body שלום 123 (abc)"), "body 123 םולש (abc)");
    assert_eq!(order("שלום 123 (abc) סוף"), "ףוס )abc( 123 םולש");
    assert_eq!(order("שלום123-עולם, a"), "a ,םלוע-123םולש");
}

/// The one that opens is at the right then, and looks like the one that closes elsewhere.
#[test]
fn a_bracket_between_such_letters_is_mirrored() {
    let drawn = |text: &str| {
        with_galley(job(text), |galley| {
            let row = &galley.rows[0].row;
            let first = row.glyphs.iter().find(|glyph| "()".contains(glyph.chr));
            let glyph = first.expect("there is a bracket");
            let corner = row.visuals.mesh.vertices[glyph.first_vertex as usize + 3];
            (
                glyph.chr,
                corner.uv - row.visuals.mesh.vertices[glyph.first_vertex as usize].uv,
            )
        })
    };
    let (sign, size) = drawn("ש (ש)");
    assert_eq!(sign, '(');
    assert_eq!(size, drawn(")").1);
}

/// Somebody could use it to show something else than what git has.
#[test]
fn a_control_character_is_not_obeyed() {
    let without = |text: &str| text.replace(super::is_control, "");
    assert_eq!(order("a \u{202e}bc\u{202c} d"), "a \u{202e}bc\u{202c} d");
    let text = "שלום \u{202d}עולם\u{202c} a";
    assert_eq!(without(&order(text)), order(&without(text)));
    assert!(!has_rtl("a \u{202e}bc \u{200f}\u{61c}"));
}

#[test]
fn only_letters_that_are_read_from_right_to_left_need_another_order() {
    for text in ["", "abc", "Nguyễn", "漢字 😀", "ö ß Ж", "ߨ"] {
        let is_other = text == "ߨ";
        assert_eq!(has_rtl(text), is_other, "{text}");
    }
}

#[test]
fn each_row_of_a_wrapped_text_is_ordered_on_its_own() {
    let job = LayoutJob {
        wrap: TextWrapping {
            max_width: 75.0,
            ..TextWrapping::default()
        },
        ..job("אחד שתיים שלוש abc ארבע")
    };
    let rows = with_galley(job, |galley| {
        let rows = galley.rows.iter();
        rows.map(|row| seen(row).trim().to_owned())
            .collect::<Vec<_>>()
    });
    assert_eq!(rows, ["םייתש דחא", "abc שולש", "עברא"]);
}

/// Draws some letters as one picture, as the window does where a font lacks a mark.
fn pictures(letters: &'static [&'static str]) -> GlyphRasterizer {
    let draw = move |request: &GlyphRasterizerRequest<'_>| {
        letters.contains(&request.cluster).then(|| RasterizedGlyph {
            bitmap: GlyphBitmap {
                image: ColorImage::filled([6, 9], Color32::WHITE),
                offset_px: vec2(0.0, -9.0),
                is_color: false,
            },
            advance_px: 9.0,
        })
    };
    GlyphRasterizer::new("pictures", draw).with_priority(FontPriority::Highest)
}

/// Check a row in which the letters `expected` are drawn as pictures.
fn check_pictures(row: &Row, expected: &str) {
    // From right to left without a gap.
    let mut right = row.glyphs[0].pos.x;
    for glyph in &row.glyphs {
        assert!((glyph.pos.x - right).abs() < 1.0, "{}", glyph.chr);
        right += glyph.advance_width;
    }
    let glyphs = row.glyphs.iter();
    let pictures = glyphs.filter(|glyph| glyph.advance_width == -9.0);
    let found: String = pictures.clone().map(|glyph| glyph.chr).collect();
    assert_eq!(found, expected);
    for glyph in pictures {
        let corner = row.visuals.mesh.vertices[glyph.first_vertex as usize].pos.x;
        let left = glyph.pos.x + glyph.advance_width;
        assert!((corner - left).abs() < 1.0, "the picture is there");
    }
}

/// The picture is the glyph of the letter, and its marks have glyphs without a width.
#[test]
fn a_letter_that_is_drawn_as_a_picture_keeps_its_place_and_its_marks() {
    let cases: [(&str, &str, &'static [&'static str]); 3] = [
        ("אב שָׁלוֹם", "שו", &["שָׁ", "וֹ"]),
        ("مرحبًا بكُم", "بك", &["بً", "كُ"]),
        ("שָׁ", "ש", &["שָׁ"]),
    ];
    for (text, expected, drawn) in cases {
        let context = Context::default();
        context.set_glyph_rasterizers(vec![pictures(drawn)]);
        let output = context.run_ui(RawInput::default(), |ui| {
            let galley = lay_out(ui, job(text));
            let row = &galley.rows[0].row;
            assert_eq!(row.text(), text);
            check_pictures(row, expected);
        });
        output.drop_without_applying_deltas();
    }
}

#[test]
fn what_is_cut_off_is_the_end_of_the_text() {
    for (text, is_left) in [("שלום עולם גדול", true), ("abc עולם גדול", false)]
    {
        let cut = LayoutJob {
            wrap: TextWrapping::truncate_at_width(52.0),
            ..job(text)
        };
        let (found, width) = with_galley(cut, |galley| {
            assert!(galley.elided, "{text}");
            (seen(&galley.rows[0]), galley.size().x)
        });
        assert!(width <= 52.0);
        assert_eq!(found.starts_with('…'), is_left, "{found}");
        assert_eq!(found.ends_with('…'), !is_left, "{found}");
    }
}

#[test]
fn a_point_leads_to_the_letter_under_it() {
    with_galley(job("ab שלום"), |galley| {
        let row = &galley.rows[0].row;
        for (column, glyph) in row.glyphs.iter().enumerate() {
            let middle = glyph.pos.x + glyph.advance_width / 2.0;
            let before = vec2(middle - glyph.advance_width / 4.0, 5.0);
            let after = vec2(middle + glyph.advance_width / 4.0, 5.0);
            assert_eq!(row::hit(galley, before).index.0, column);
            assert_eq!(row::hit(galley, after).index.0, column + 1);
            assert_eq!(row::over(galley, before), Some(column));
        }
        let word = row::extents(row, 3..7);
        assert_eq!(word.len(), 1, "the word is in one piece");
        // The cursor at the end is at the left of the word.
        let end = galley.pos_from_cursor(CCursor::new(7)).left();
        assert!((end - word[0].0).abs() < 1.0);
        assert_eq!(row::extents(row, 1..5).len(), 2);
    });
}

fn galleys(shapes: &[ClippedShape]) -> Vec<Arc<Galley>> {
    let shapes = shapes.iter();
    let galleys = shapes.filter_map(|clipped| match &clipped.shape {
        Shape::Text(text) => Some(Arc::clone(&text.galley)),
        _ => None,
    });
    galleys.collect()
}

/// That holds for what egui draws of its own as well.
#[test]
fn every_text_in_the_window_is_ordered_once() {
    let context = Context::default();
    context.add_plugin(Reordering::default());
    let draw = || {
        let output = context.run_ui(RawInput::default(), |ui| {
            ui.label("שלום עולם");
            ui.label("plain");
        });
        let galleys = galleys(&output.shapes);
        output.drop_without_applying_deltas();
        galleys
    };
    let first = draw();
    assert_eq!(seen(&first[0].rows[0]), "םלוע םולש");
    assert_eq!(first[0].text(), "שלום עולם");
    let second = draw();
    assert!(Arc::ptr_eq(&first[0], &second[0]), "it is kept");
}

#[test]
fn code_begins_at_the_left() {
    let runs = |base| {
        let text = "1 = עולם";
        let paragraph = Paragraph::new(text, base, Controls::Signs);
        let runs = paragraph.runs(0..text.len()).into_iter();
        runs.map(|run| text.get(run.bytes).unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(runs(Base::Left), ["1 = ", "עולם"]);
    assert_eq!(runs(Base::FirstLetter), [" = עולם", "1"]);
}

/// A field with the cursor in it, and a text that was there before.
fn field() -> (gitgrs_fixture::Fixture, Stage) {
    let fixture = gitgrs_fixture::Fixture::new();
    fixture.commit_file("file", "1\n", "שלום עולם");
    fixture.write("file", "2\n");
    fixture.git(["add", "file"]);
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("Skip commit hooks");
    stage.click("Commit");
    stage.wait_for("Add signature");
    stage.click("Amend previous commit");
    stage.wait_for("שלום עולם");
    stage.click("שלום עולם");
    (fixture, stage)
}

/// Select something in the message, copy it, and say what that was.
fn copied(stage: &mut Stage) -> Option<String> {
    stage.send(Event::Copy);
    stage.copied.take()
}

#[test]
fn what_is_dragged_over_in_the_message_is_what_was_under_the_pointer() {
    let (_fixture, mut stage) = field();
    let text = stage.find("שלום עולם");
    // The first word is at the right.
    let middle = pos2(text.center().x, text.center().y);
    stage.drag(
        text.right_center() - vec2(1.0, 0.0),
        middle + vec2(text.width() * 0.1, 0.0),
    );
    assert_eq!(copied(&mut stage).as_deref(), Some("שלום"));
}

#[test]
fn the_arrow_keys_go_where_they_point() {
    let (_fixture, mut stage) = field();
    stage.key(Modifiers::COMMAND, Key::Home);
    for _ in 0..4 {
        stage.key(Modifiers::SHIFT, Key::ArrowLeft);
    }
    stage.picture("rtl-message");
    assert_eq!(copied(&mut stage).as_deref(), Some("שלום"));
    stage.key(Modifiers::NONE, Key::ArrowLeft);
    stage.write("!");
    stage.wait_for("שלום! עולם");
}
