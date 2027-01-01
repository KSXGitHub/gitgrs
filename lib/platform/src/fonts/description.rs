use std::str::FromStr;

#[cfg(test)]
mod tests;

/// How heavy a font is, from 1 to 1000.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FontWeight(pub u16);

impl FontWeight {
    pub const REGULAR: Self = Self(400);
    pub const BOLD: Self = Self(700);

    /// Read a word such as `Semi-Bold`.
    fn named(word: &str) -> Option<Self> {
        Some(Self(match word.replace('-', "").to_lowercase().as_str() {
            "thin" => 100,
            "ultralight" | "extralight" => 200,
            "light" => 300,
            "semilight" | "demilight" => 350,
            "book" => 380,
            "regular" | "normal" => 400,
            "medium" => 500,
            "semibold" | "demibold" => 600,
            "bold" => 700,
            "ultrabold" | "extrabold" => 800,
            "heavy" | "black" => 900,
            _ => return None,
        }))
    }
}

/// A font as the settings of a desktop name it, such as `Ubuntu Sans Medium 11`.
#[derive(Clone, Debug, PartialEq)]
pub struct FontDescription {
    pub family: String,
    pub weight: FontWeight,
    /// In the unit of the desktop, of which there are 72 in an inch.
    pub size: Option<f32>,
}

impl FontDescription {
    /// Read a description. Styles other than the weight are left out.
    #[must_use]
    pub fn parse(description: &str) -> Self {
        // A list of families ends with a comma, and the first family is the preferred one.
        let (families, styles) = description.rsplit_once(',').unwrap_or(("", description));
        let mut words: Vec<_> = styles
            .split_whitespace()
            .filter(|word| !word.starts_with('@'))
            .collect();
        let size = words
            .last()
            .map(|word| f32::from_str(word))
            .and_then(Result::ok);
        if size.is_some() {
            words.pop();
        }
        let mut weight = None;
        while let Some(word) = words.last() {
            let named = FontWeight::named(word);
            if named.is_none() && !is_other_style(word) {
                break;
            }
            weight = weight.or(named);
            words.pop();
        }
        let family = families.split(',').next().unwrap_or_default().trim();
        Self {
            family: match family {
                "" => words.join(" "),
                _ => family.to_owned(),
            },
            weight: weight.unwrap_or(FontWeight::REGULAR),
            size: size
                .filter(|size| size.is_finite())
                .filter(|size| *size > 0.0),
        }
    }
}

fn is_other_style(word: &str) -> bool {
    ["italic", "oblique", "roman"].contains(&word.to_lowercase().as_str())
}
