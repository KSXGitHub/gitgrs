use bstr::{BStr, ByteSlice};
use gitgrs_git::{Commit, Identity};
use gix::date::time::format::GIT_RFC2822;
use std::{
    borrow::Cow,
    io::{self, Write},
};

/// The date is always this one, which tells programs that the file is not a real mailbox.
const SEPARATOR_DATE: &str = "Mon Sep 17 00:00:00 2001";

/// How many bytes of an encoded word are its text. The whole of it may have 75.
const ENCODED_WORD: usize = 60;

/// Write everything about the commit that is not in its tree, as a mail.
pub(crate) fn write_header(output: &mut impl Write, commit: &Commit) -> io::Result<()> {
    let (author, message) = (&commit.author, &commit.message);
    let date = author.timestamp.time().format_or_unix(GIT_RFC2822);
    writeln!(output, "From {} {SEPARATOR_DATE}", commit.id)?;
    writeln!(output, "From: {}", address(&author.identity))?;
    writeln!(output, "Date: {date}")?;
    writeln!(output, "Subject: [PATCH] {}", header(&message.subject))?;
    if !message.body.is_ascii() {
        writeln!(output, "MIME-Version: 1.0")?;
        writeln!(output, "Content-Type: text/plain; charset=UTF-8")?;
        writeln!(output, "Content-Transfer-Encoding: 8bit")?;
    }
    writeln!(output)?;
    if !message.body.is_empty() {
        writeln!(output, "{}\n", message.body)?;
    }
    writeln!(output, "---")
}

fn address(identity: &Identity) -> String {
    let name = identity.name.to_str_lossy();
    let email = one_line(identity.email.as_bstr());
    let name = if name.is_ascii() && name.contains(is_special) {
        let name = one_line(identity.name.as_bstr());
        format!(r#""{}""#, name.replace('\\', r"\\").replace('"', r#"\""#))
    } else {
        header(&name).into_owned()
    };
    format!("{name} <{email}>")
}

fn is_special(letter: char) -> bool {
    r#"()<>[]:;@\,.""#.contains(letter)
}

fn one_line(text: &BStr) -> String {
    text.to_str_lossy().replace(['\r', '\n'], " ")
}

/// The text of a header, encoded if a mail could not hold it otherwise.
fn header(text: &str) -> Cow<'_, str> {
    let is_plain = text.bytes().all(|byte| matches!(byte, b' '..=b'~')) && !text.contains("=?");
    if is_plain {
        return text.into();
    }
    let mut words = Vec::new();
    let mut word = String::new();
    for letter in text.chars() {
        let encoded = encode(letter);
        if word.len().saturating_add(encoded.len()) > ENCODED_WORD {
            words.push(std::mem::take(&mut word));
        }
        word.push_str(&encoded);
    }
    words.push(word);
    let words = words.into_iter().map(|word| format!("=?UTF-8?q?{word}?="));
    words.collect::<Vec<_>>().join("\n ").into()
}

fn encode(letter: char) -> String {
    match letter {
        ' ' => "_".to_owned(),
        'a'..='z' | 'A'..='Z' | '0'..='9' | '!' | '*' | '+' | '-' | '/' => letter.to_string(),
        _ => {
            let mut bytes = [0; 4];
            let bytes = letter.encode_utf8(&mut bytes).bytes();
            bytes.map(|byte| format!("={byte:02X}")).collect()
        }
    }
}

#[cfg(test)]
mod tests;
