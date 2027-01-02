use super::takes_mail;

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
