//! What gitgrs does with text other than git's own: searching it, finding the links in
//! it, and reading and writing dates.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use control::{is_hidden, spell_controls, spell_controls_in_lines};
pub use date_format::{DateFormat, InvalidDateFormat, PREDEFINED_DATE_FORMATS};
pub use date_input::{InvalidDate, parse_date};
pub use jiff::ZonedDateTime;
pub use link::{CustomLink, InvalidPattern, Link, find_links};
pub use lookalike::hidden_difference;
pub use mail::{is_mail_address, mail_uri, recipient, takes_mail};
pub use margin::{Margins, subject_end};
pub use needle::Needle;
pub use noreply::ForgeAccount;

mod control;
mod date_format;
mod date_input;
mod link;
mod lookalike;
mod mail;
mod margin;
mod needle;
mod noreply;
mod take;
