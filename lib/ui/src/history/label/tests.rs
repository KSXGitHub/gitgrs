use super::{Kind, Label, MOST_OF_ROW, MOST_WIDTH, labels, show_labels};
use crate::{history::sidebar::RowKey, theme::Theme};
use egui::{Context, Id, RawInput, Rect, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_git::{RefName, Repository};
use pretty_assertions::assert_eq;

fn texts(fixture: &Fixture) -> Vec<String> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let commit = repository.resolve("HEAD".into()).expect("it exists");
    let labels = labels(&repository.refs().expect("read the refs"));
    labels[&commit]
        .iter()
        .map(|label| label.job(&label.text).text)
        .collect()
}

#[test]
fn what_is_checked_out_comes_first() {
    let fixture = Fixture::new();
    fixture.commit("one");
    for name in ["tags/a", "remotes/origin/a", "heads/a", "notes/a"] {
        fixture.git(["update-ref", &format!("refs/{name}"), "HEAD"]);
    }
    let rest = ["a", "origin/a", "a", "refs/notes/a"];
    assert_eq!(texts(&fixture), [&["HEAD -> main"], &rest[..]].concat());
    fixture.git(["checkout", "--quiet", "--detach"]);
    assert_eq!(
        texts(&fixture),
        [&["HEAD", "a", "main"], &rest[1..]].concat(),
    );
}

const KINDS: [Kind; 5] = [
    Kind::Branch,
    Kind::Remote,
    Kind::Tag,
    Kind::Stash,
    Kind::Other,
];

#[test]
fn every_kind_has_a_colour_of_its_own() {
    let colours = KINDS.map(Kind::colour);
    for (index, colour) in colours.iter().enumerate() {
        assert!(colour.is_opaque() && !colours[..index].contains(colour));
    }
}

/// Where the labels with these names end, in a row that begins at 10.
fn ends(context: &Context, names: &[&str], width: f32) -> Vec<f32> {
    let label = |(index, name): (usize, &&str)| Label {
        key: RowKey::Ref(RefName::new(format!("refs/heads/{index}")).expect("a valid name")),
        kind: Kind::Branch,
        text: (*name).to_owned(),
        is_head: false,
    };
    let labels: Vec<_> = names.iter().enumerate().map(label).collect();
    let row = Rect::from_min_size(pos2(10.0, 0.0), vec2(width, 24.0));
    let mut ends = Vec::new();
    let mut output = context.run_ui(RawInput::default(), |ui| {
        let (_, shown) = show_labels(ui, row, Id::NULL, &labels, &Theme::dark());
        ends = shown.iter().map(|(_, label)| label.rect.right()).collect();
    });
    output.textures_delta.clear();
    ends
}

#[test]
fn as_many_labels_are_shown_as_fit_beside_the_subject() {
    let names = ["main", "feature", "origin/main", "v1.0", "v1.1"];
    let context = Context::default();
    let all = ends(&context, &names, 2000.0);
    assert_eq!(all.len(), names.len());
    // None of them is cut in a row of this width.
    for width in 200..700_u16 {
        let width = f32::from(width);
        let limit = 10.0 + width * MOST_OF_ROW;
        let fitting = all.iter().filter(|end| **end <= limit).count();
        let expected: Vec<_> = all.iter().copied().take(fitting).collect();
        assert_eq!(ends(&context, &names, width), expected, "{width}");
    }
}

#[test]
fn a_long_name_is_cut_to_the_room_for_it() {
    let context = Context::default();
    let name = "long-".repeat(40);
    for width in [200.0, 300.0, 600.0] {
        let room = MOST_WIDTH.min(width * MOST_OF_ROW);
        let taken = ends(&context, &[&name], width)[0] - 10.0;
        assert!(
            (room - 16.0..=room + 1.0).contains(&taken),
            "{taken} {room}",
        );
    }
}
