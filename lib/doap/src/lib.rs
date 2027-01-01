//! Reads the [description of a project][doap], which those of GNOME have in their repository.
//!
//! [doap]: https://github.com/ewilderj/doap

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

use derive_more::{Display, Error};
use roxmltree::{Document, Node, ParsingOptions};

const NAMESPACE: &str = "http://usefulinc.com/ns/doap#";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
/// A description is not this long. The file comes from whoever made the repository.
const MOST_NODES: u32 = 10_000;

/// What a project says about itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Project {
    pub name: Option<String>,
    /// In one line.
    pub description: Option<String>,
    /// The programming languages.
    pub languages: Vec<String>,
}

#[derive(Debug, Display, Error)]
pub enum DoapError {
    #[display("it is not XML: {_0}")]
    Malformed(roxmltree::Error),
    #[display("it describes no project")]
    NoProject,
}

/// Read the first project that a file describes.
///
/// # Errors
///
/// If there is none.
pub fn parse(text: &str) -> Result<Project, DoapError> {
    let options = ParsingOptions {
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(DoapError::Malformed)?;
    let mut nodes = document.descendants();
    let project = nodes.find(|node| node.has_tag_name((NAMESPACE, "Project")));
    let project = project.ok_or(DoapError::NoProject)?;
    let short = text_of(project, "shortdesc");
    Ok(Project {
        name: text_of(project, "name"),
        description: short.or_else(|| text_of(project, "description")),
        languages: children(project, "programming-language")
            .filter_map(line)
            .collect(),
    })
}

fn children<'node, 'input: 'node>(
    project: Node<'node, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'node, 'input>> {
    let children = project.children();
    children.filter(move |child| child.has_tag_name((NAMESPACE, name)))
}

/// The text of a property. Of several, one that names no language is preferred, and then the
/// English one.
fn text_of(project: Node<'_, '_>, name: &'static str) -> Option<String> {
    let rank = |node: &Node<'_, '_>| match node.attribute((XML, "lang")) {
        None => 0,
        Some(language) if language.starts_with("en") => 1,
        Some(_) => 2,
    };
    let filled = children(project, name).filter(|node| line(*node).is_some());
    filled.min_by_key(rank).and_then(line)
}

/// The text in an element without its line breaks, unless it is empty.
fn line(node: Node<'_, '_>) -> Option<String> {
    let texts = node.descendants().filter(Node::is_text);
    let text: String = texts.filter_map(|text| text.text()).collect();
    let words: Vec<_> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

#[cfg(test)]
mod tests;
