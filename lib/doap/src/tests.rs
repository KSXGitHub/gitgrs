use crate::{DoapError, Project, parse};
use pretty_assertions::assert_eq;
use text_block_macros::text_block;

/// The properties of a project in a file like those of GNOME.
fn file(properties: &str) -> String {
    let start = text_block! {
        r#"<?xml version="1.0" encoding="UTF-8"?>"#
        r#"<Project xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#""#
        r#"  xmlns:foaf="http://xmlns.com/foaf/0.1/""#
        r#"  xmlns="http://usefulinc.com/ns/doap#">"#
    };
    format!("{start}\n{properties}\n</Project>\n")
}

fn read(properties: &str) -> Project {
    parse(&file(properties)).expect("read the file")
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

#[test]
fn a_project_has_a_name_a_description_and_languages() {
    let project = read(text_block! {
        r#"<name xml:lang="en">viewer</name>"#
        "<shortdesc>Look at"
        "  a <b>thing</b> &amp; more</shortdesc>"
        "<description>A long story.</description>"
        r#"<homepage rdf:resource="https://example.com"/>"#
        "<programming-language>Vala</programming-language>"
        "<programming-language> C </programming-language>"
        "<programming-language/>"
        "<maintainer><foaf:Person><foaf:name>Ada</foaf:name></foaf:Person></maintainer>"
    });
    let expected = Project {
        name: some("viewer"),
        description: some("Look at a thing & more"),
        languages: vec!["Vala".to_owned(), "C".to_owned()],
    };
    assert_eq!(project, expected);
}

#[test]
fn what_is_missing_is_left_out() {
    assert_eq!(read(""), Project::default());
    let project = read("<shortdesc> </shortdesc><description>Long</description>");
    assert_eq!(project.description, some("Long"));
    // This one is the name of something else.
    let project = read("<release><Version><name>stable</name></Version></release>");
    assert_eq!(project.name, None);
}

#[test]
fn a_text_in_no_language_or_in_english_is_preferred() {
    let german = r#"<name xml:lang="de">Betrachter</name>"#;
    let english = r#"<name xml:lang="en_GB">Viewer</name>"#;
    assert_eq!(read(german).name, some("Betrachter"));
    assert_eq!(read(&format!("{german}{english}")).name, some("Viewer"));
    let plain = "<name>viewer</name>";
    let all = format!("{german}{english}{plain}");
    assert_eq!(read(&all).name, some("viewer"));
}

#[test]
fn a_project_may_be_inside_of_something() {
    let project = text_block! {
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#""#
        r#"  xmlns:doap="http://usefulinc.com/ns/doap#">"#
        "<doap:Project><doap:name>inner</doap:name></doap:Project>"
        "<doap:Project><doap:name>second</doap:name></doap:Project>"
        "</rdf:RDF>"
    };
    assert_eq!(parse(project).expect("read the file").name, some("inner"));
}

#[test]
fn a_file_that_is_none_is_refused() {
    for text in ["", "viewer", "<Project>", "\u{feff}", "<a>&b;</a>"] {
        let refused = parse(text);
        assert!(matches!(refused, Err(DoapError::Malformed(_))), "{text}");
    }
    // Without the namespace it is some other file.
    let refused = parse("<Project><name>a</name></Project>");
    assert!(matches!(refused, Err(DoapError::NoProject)));
}

#[test]
fn a_file_cannot_take_all_the_memory() {
    let many = "<name>a</name>".repeat(20_000);
    assert!(matches!(parse(&file(&many)), Err(DoapError::Malformed(_))));
    let deep = "<a>".repeat(100_000);
    assert!(matches!(parse(&deep), Err(DoapError::Malformed(_))));
    let bomb = text_block! {
        r#"<!DOCTYPE a [<!ENTITY b "bbbbbbbb"><!ENTITY c "&b;&b;&b;&b;">]>"#
        "<a>&c;&c;&c;</a>"
    };
    assert!(matches!(parse(bomb), Err(DoapError::Malformed(_))));
}
