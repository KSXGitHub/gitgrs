use super::{is_mail_address, mail_uri, recipient, takes_mail};
use pretty_assertions::assert_eq;

#[test]
fn a_program_takes_no_mail() {
    for address in [
        "noreply@anthropic.com",
        "NoReply@GitHub.com",
        "no-reply@google.com",
        "no_reply@a.dev",
        "no.reply@a.dev",
        "do-not-reply@a.dev",
        "do_not_reply@a.dev",
        "donotreply@a.dev",
        "noreply+abc@a.dev",
        "noreply-gerritcodereview@google.com",
        "git-no-reply-98791657@a.dev",
        "git-no-reply98791657@a.dev",
        "Somebody noreply@a.dev",
        "nobody@k8s.io",
        "root@a.dev",
        "gnome-sysadmin@gnome.org",
    ] {
        assert!(!takes_mail(address), "{address}");
    }
}

#[test]
fn an_address_that_hides_another_one_takes_no_mail() {
    for address in [
        "octocat@users.noreply.github.com",
        "583231+octocat@users.noreply.github.com",
        "49699333+dependabot[bot]@users.noreply.github.com",
        "octocat@user.noreply.github.com",
        "12-tanuki@users.noreply.gitlab.com",
        "tanuki@users.noreply.gitlab.gnome.org",
        "project_123_bot_4ffca233d8298ea1@noreply.gitlab.com",
        "beaver@noreply.codeberg.org",
        "tea@noreply.git.a.dev",
        "drop@12.no-reply.drupal.org",
    ] {
        assert!(!takes_mail(address), "{address}");
    }
}

#[test]
fn a_host_without_mail_takes_none() {
    for address in [
        "",
        "ann",
        "@a.dev",
        "ann@",
        "ann@localhost",
        "ann@unknown",
        "ann@612f8ebc-c883-4be0-9ee0-a4e9ef946e3a",
        "ann@1.2.3",
        "ann@10.0.0.1",
        "ann@laptop.local",
        "ann@localhost.localdomain",
        "ann@a.invalid",
        "ann@a.test",
        "you@example.com",
        "you@mail.example.org.",
    ] {
        assert!(!takes_mail(address), "{address}");
    }
}

#[test]
fn a_person_whose_address_only_looks_similar_takes_mail() {
    for address in [
        "ann@a.dev",
        "ann+noreply@a.dev",
        "noreplyson@a.dev",
        "jeno.replyka@a.dev",
        "eno-reply@a.dev",
        "nore.ply@a.dev",
        "reply@a.dev",
        "groot@a.dev",
        "root.ann@a.dev",
        "nobody.else@a.dev",
        "ann@noreplying.dev",
        "ann@myexample.com",
        "ann@example.com.vn",
        "ann@thelocal.se",
        "ann@contest.dev",
        "ann@users.sourceforge.net",
        "Đặng@thư.vn",
    ] {
        assert!(takes_mail(address), "{address}");
    }
}

#[test]
fn what_is_not_one_plain_address_takes_no_mail() {
    for address in [
        "ann@a.dev,ben@a.dev",
        "ann@a.dev ben@a.dev",
        "ann@a.dev\nben@a.dev",
        "ann@a.dev?subject=x",
        "ann@a.dev>",
        "ann ann@a.dev",
        "ann;ben@a.dev",
        "a\u{200b}nn@a.dev",
        "ann@a.d\u{202e}ev",
    ] {
        assert!(!takes_mail(address), "{address}");
    }
    let named = |length: usize| format!("{}@a.dev", "a".repeat(length));
    assert!(takes_mail(&named(314)));
    assert!(!takes_mail(&named(315)));
}

#[test]
fn a_link_holds_one_recipient_and_nothing_else() {
    for (address, expected) in [
        ("ann-b.c_d@a.dev", "mailto:ann-b.c_d@a.dev"),
        ("ann+git@a.dev", "mailto:ann%2Bgit@a.dev"),
        (
            "50%?a=b&c#d/e@a.dev",
            "mailto:50%25%3Fa%3Db%26c%23d%2Fe@a.dev",
        ),
        ("đặng@thư.vn", "mailto:%C4%91%E1%BA%B7ng@th%C6%B0.vn"),
    ] {
        assert!(takes_mail(address), "{address}");
        let uri = mail_uri(address);
        assert_eq!(uri, expected);
        assert_eq!(recipient(&uri).as_deref(), Some(address));
    }
    assert_eq!(mail_uri("a b,c"), "mailto:a%20b%2Cc");
}

#[test]
fn the_rest_of_a_link_to_an_address_is_left_out() {
    for uri in [
        "mailto:ann@a.dev",
        "MAILTO:ann@a.dev?subject=Hello&cc=ben@a.dev",
        "mailto:ann@a.dev,ben@a.dev",
        "mailto:%61nn%40a.dev",
        "mailto:ann@a.dev#top",
    ] {
        assert_eq!(recipient(uri).as_deref(), Some("ann@a.dev"), "{uri}");
    }
    for uri in [
        "https://a.dev",
        "ann@a.dev",
        "mailto:",
        "mailto:?to=ann@a.dev",
        "mailto:ann@a.dev%2Cben@a.dev",
        "mailto:ann@a.dev%3Fcc=ben@a.dev",
        "mailto:ann@a.dev%0Abcc:ben@a.dev",
        "mailto:%ff@a.dev",
        "mailto:noreply%40a.dev",
    ] {
        assert_eq!(recipient(uri), None, "{uri}");
    }
}

#[test]
fn an_address_is_plain_even_if_it_takes_no_mail() {
    for address in [
        "noreply@anthropic.com",
        "1+ada@users.noreply.github.com",
        "ada@example.com",
        "o'hara@a.dev",
    ] {
        assert!(is_mail_address(address), "{address}");
    }
    for text in [
        "",
        "ada",
        "@a.dev",
        "ada@localhost",
        "ada@a.dev user:eve",
        r#""ada"@a.dev"#,
        "user:eve@a.dev",
        "ada@a.dev:80",
        "ada\n@a.dev",
        "ada@b@a.dev",
        "(ada)@a.dev",
    ] {
        assert!(!is_mail_address(text), "{text}");
    }
}
