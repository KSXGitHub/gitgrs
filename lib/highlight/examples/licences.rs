//! Prints the licences of the syntaxes and of the colour schemes for `just licences`: the path
//! of each text and the text, with a NUL character after either.

use std::io::{self, Write};

fn main() -> io::Result<()> {
    let listing = two_face::acknowledgement::listing();
    let mut output = io::stdout().lock();
    for licence in listing.for_syntaxes().iter().chain(listing.for_themes()) {
        let path = licence.rel_path.display();
        write!(output, "{path}\0{}\0", licence.text)?;
    }
    Ok(())
}
