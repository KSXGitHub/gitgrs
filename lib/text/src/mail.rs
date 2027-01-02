use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

const SCHEME: &str = "mailto:";

/// What a program for mail could take for something other than a part of the address.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'@')
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

/// The most bytes that RFC 5321 lets an address have.
const LONGEST: usize = 320;

/// Names of roles that nobody reads the mail of.
const DEAF: [&str; 6] = [
    "dev-null",
    "devnull",
    "gnome-sysadmin",
    "localhost",
    "nobody",
    "root",
];

/// How a program says that an answer leads nowhere, with a space between the words.
const NO_REPLY: [&str; 4] = ["do not reply", "donotreply", "no reply", "noreply"];

/// Names without a server for mail: those that RFC 2606 and RFC 6761 reserve, that of the local
/// network in RFC 6762, and the one that a computer without a domain gives itself.
const NOWHERE: [&str; 9] = [
    "example",
    "example.com",
    "example.net",
    "example.org",
    "invalid",
    "local",
    "localdomain",
    "localhost",
    "test",
];

/// Whether a text is one plain e-mail address, without quotes, spaces or anything else around it.
/// Nobody may read what is sent there.
#[must_use]
pub fn is_mail_address(text: &str) -> bool {
    let Some((name, domain)) = text.rsplit_once('@') else {
        return false;
    };
    let is_name = !name.is_empty() && name.chars().all(is_in_name);
    text.len() <= LONGEST && is_name && is_host(without_dot(domain))
}

/// A domain may end with a dot, which changes nothing.
fn without_dot(domain: &str) -> &str {
    domain.strip_suffix('.').unwrap_or(domain)
}

/// Whether a person may read what is sent to an e-mail address. Nobody does if it belongs to a
/// program, hides the address of somebody on a forge, or has a domain that gets no mail. What
/// is more than one plain address does not count as one.
#[must_use]
pub fn takes_mail(address: &str) -> bool {
    let address = address.to_lowercase();
    let Some((name, domain)) = address.rsplit_once('@') else {
        return false;
    };
    let domain = without_dot(domain);
    // What follows a plus sign only sorts the mail of whoever is before it.
    let name = name.split('+').next().unwrap_or_default();
    is_mail_address(&address)
        && !name.is_empty()
        && !DEAF.contains(&name)
        && !says_no_reply(name)
        && !domain.split('.').any(says_no_reply)
        && !NOWHERE.iter().any(|nowhere| is_within(domain, nowhere))
}

/// Whether mail can go there. It cannot go to a number, as the one of a version is.
pub(crate) fn is_host(host: &str) -> bool {
    let Some((domain, top)) = host.rsplit_once('.') else {
        return false;
    };
    let is_in_host = |letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '.');
    let is_top = top.starts_with(char::is_alphabetic) && top.chars().nth(1).is_some();
    is_top && host.chars().all(is_in_host) && domain.split('.').all(|label| !label.is_empty())
}

/// Whether RFC 5322 and RFC 6531 let a character be in the name without quotes.
fn is_in_name(letter: char) -> bool {
    letter.is_alphanumeric() || ".!#$%&'*+-/=?^_`{|}~".contains(letter)
}

/// The link that opens a program for mail with this recipient and nothing else.
#[must_use]
pub fn mail_uri(address: &str) -> String {
    format!("{SCHEME}{}", utf8_percent_encode(address, ENCODED))
}

/// Whether a link is one to an e-mail address, which may be a wrong one.
pub(crate) fn is_mail_uri(uri: &str) -> bool {
    let start = uri.get(..SCHEME.len());
    start.is_some_and(|start| start.eq_ignore_ascii_case(SCHEME))
}

/// The first address that a `mailto:` link leads to, without the subject or whatever else it
/// has, if somebody may read mail there.
#[must_use]
pub fn recipient(uri: &str) -> Option<String> {
    let link = uri.get(SCHEME.len()..).filter(|_| is_mail_uri(uri))?;
    let address = link.split(['?', '#', ',']).next()?;
    let address = percent_decode_str(address).decode_utf8().ok()?;
    takes_mail(&address).then(|| address.into_owned())
}

/// Whether some whole words of a name say it, as in `no-reply` or `noreply-gerrit`.
fn says_no_reply(name: &str) -> bool {
    let is_between = |letter: char| !letter.is_alphabetic();
    let words = format!(" {} ", name.replace(is_between, " "));
    let mut phrases = NO_REPLY.iter().map(|phrase| format!(" {phrase} "));
    phrases.any(|phrase| words.contains(&phrase))
}

fn is_within(domain: &str, parent: &str) -> bool {
    let rest = domain.strip_suffix(parent);
    rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

#[cfg(test)]
mod tests;
