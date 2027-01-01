use egui::Color32;
use gitgrs_git::{ConfigGroup, Repository};
use gitgrs_text::{CustomLink, Link, find_links};

/// What counts as a link in the message of a commit, apart from addresses.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct MessageLinks {
    patterns: Vec<CustomLink>,
    /// The colour of each pattern that has one of its own.
    colours: Vec<Option<Color32>>,
    /// The names of those whose pattern is not a regular expression.
    pub(crate) invalid: Vec<String>,
}

impl MessageLinks {
    pub(super) fn read(repository: &Repository) -> Self {
        let mut links = Self::default();
        for group in repository.config_groups("gitg.custom-link") {
            links.add(&group);
        }
        links
    }

    fn add(&mut self, group: &ConfigGroup) {
        let pattern = group.text("regexp").or_else(|| group.text("regex"));
        let Some((pattern, replacement)) = pattern.zip(group.text("replacement")) else {
            return;
        };
        match CustomLink::new(&pattern, replacement) {
            Ok(link) => {
                let colour = group.text("color");
                self.colours.push(colour.as_deref().and_then(parse_colour));
                self.patterns.push(link);
            }
            Err(_) => self.invalid.push(group.name.to_string()),
        }
    }

    pub(crate) fn find(&self, text: &str) -> Vec<Link> {
        find_links(text, &self.patterns)
    }

    /// The colour of a link, unless it is the one of every other link.
    pub(crate) fn colour(&self, link: &Link) -> Option<Color32> {
        self.colours.get(link.custom?).copied().flatten()
    }
}

/// A colour in the notation of CSS.
fn parse_colour(text: &str) -> Option<Color32> {
    let [red, green, blue, _] = csscolorparser::parse(text).ok()?.to_rgba8();
    Some(Color32::from_rgb(red, green, blue))
}

#[cfg(test)]
mod tests;
