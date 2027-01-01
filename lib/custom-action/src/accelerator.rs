use crate::take::take_while;

/// The keys that run an action, as in `<Ctrl><Shift>E`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Accelerator {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    /// The name of the key, such as `E`, `F5` or `Return`.
    pub key: String,
}

impl Accelerator {
    /// Nothing for a text with a modifier that no keyboard has, or without a key.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut accelerator = Self::default();
        let mut rest = text.trim();
        while let Some((modifier, after)) = take_modifier(rest) {
            match modifier.to_ascii_lowercase().as_str() {
                "control" | "ctrl" | "ctl" | "primary" => accelerator.control = true,
                "shift" | "shft" => accelerator.shift = true,
                "alt" | "mod1" => accelerator.alt = true,
                _ => return None,
            }
            rest = after;
        }
        accelerator.key = rest.to_owned();
        (!rest.is_empty()).then_some(accelerator)
    }
}

/// A name between angle brackets.
fn take_modifier(input: &str) -> Option<(&str, &str)> {
    let (name, rest) = take_while(input.strip_prefix('<')?, |letter| letter != '>')?;
    Some((name, rest.strip_prefix('>')?))
}

#[cfg(test)]
mod tests;
