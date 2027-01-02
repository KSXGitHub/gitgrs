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

/// Whether a person may read what is sent to an e-mail address. Nobody does if it belongs to a
/// program, hides the address of somebody on a forge, or has a domain that gets no mail.
#[must_use]
pub fn takes_mail(address: &str) -> bool {
    let address = address.to_lowercase();
    let Some((name, domain)) = address.rsplit_once('@') else {
        return false;
    };
    let domain = domain.strip_suffix('.').unwrap_or(domain);
    // What follows a plus sign only sorts the mail of whoever is before it.
    let name = name.split('+').next().unwrap_or_default();
    !name.is_empty()
        && !DEAF.contains(&name)
        && !says_no_reply(name)
        && is_host(domain)
        && !domain.split('.').any(says_no_reply)
        && !NOWHERE.iter().any(|nowhere| is_within(domain, nowhere))
}

/// Whether mail can go there. It cannot go to a number, as the one of a version is.
pub(crate) fn is_host(host: &str) -> bool {
    let Some((domain, top)) = host.rsplit_once('.') else {
        return false;
    };
    let is_top = top.starts_with(char::is_alphabetic) && top.chars().nth(1).is_some();
    is_top && domain.split('.').all(|label| !label.is_empty())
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
