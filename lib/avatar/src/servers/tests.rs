use super::{gravatar_hash, path_below};
use pretty_assertions::assert_eq;

#[test]
fn only_a_url_of_gravatar_has_a_hash() {
    let found = gravatar_hash("https://secure.gravatar.com/avatar/0bc8?s=80&d=identicon");
    assert_eq!(found, Some("0bc8"));
    let found = gravatar_hash("https://www.gravatar.com/avatar/0bc8");
    assert_eq!(found, Some("0bc8"));
    let others = [
        "https://gravatar.com.example.com/avatar/0bc8",
        "http://secure.gravatar.com/avatar/0bc8",
        "https://secure.gravatar.com/avatar/",
        "https://secure.gravatar.com/avatar/0bc8/../x",
    ];
    for url in others {
        assert_eq!(gravatar_hash(url), None, "{url}");
    }
}

#[test]
fn a_path_is_one_of_the_same_server() {
    let path = |url| path_below(url, "https://gitlab.com", "/uploads/");
    assert_eq!(path("/uploads/1/a_b.png"), Some("/uploads/1/a_b.png"));
    let found = path("https://gitlab.com/uploads/1/a%20b.png");
    assert_eq!(found, Some("/uploads/1/a%20b.png"));
    let found = path("https://gitlab.com/uploads/1/a.png?v=17#x");
    assert_eq!(found, Some("/uploads/1/a.png"));
    let others = [
        "https://example.com/uploads/1/a.png",
        "https://gitlab.com.example.com/uploads/1/a.png",
        "https://gitlab.com@example.com/uploads/1/a.png",
        "//example.com/uploads/1/a.png",
        "https://gitlab.com/logout",
        "/uploads/../logout",
        "/uploads/a.png#x",
        "/?/uploads/a.png",
        "/uploads/a b.png",
        r"/uploads/\example.com",
    ];
    for url in others {
        assert_eq!(path(url), None, "{url}");
    }
}
