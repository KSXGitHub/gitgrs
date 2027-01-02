use super::{User, parse};
use pretty_assertions::assert_eq;

fn user(id: u64, avatar_url: Option<&str>) -> User {
    let avatar_url = avatar_url.map(str::to_owned);
    User { id, avatar_url }
}

#[test]
fn the_picture_of_each_user_is_read() {
    let text = r#" [ {"id":116, "username":"ada","name":"A \"da\" \\, }] \ud83d\u00e9",
        "locked":false, "public_email":null,
        "avatar_url":"https:\/\/gitlab.com/a?s=80\u0026d=x"},
        {"avatar_url":null,"id":7}] "#;
    let expected = vec![
        user(116, Some("https://gitlab.com/a?s=80&d=x")),
        user(7, None),
    ];
    assert_eq!(parse(text), Some(expected));
    assert_eq!(parse("[]"), Some(vec![]));
    let letters = parse(r#"[{"id":1,"avatar_url":"\b\f\n\r\t"}]"#);
    assert_eq!(letters, Some(vec![user(1, Some("\u{8}\u{c}\n\r\t"))]));
}

#[test]
fn what_has_another_form_is_not_read() {
    let texts = [
        "",
        "<html>",
        r#"{"id":1}"#,
        r#"[{"id":1}"#,
        r#"[{"id":1}] more"#,
        r#"[{"id":"1"}]"#,
        r#"[{"avatar_url":"a"}]"#,
        r#"[{"id":1,"avatar_url":"a\"#,
        r#"[{"id":1,"name":"\u12"}]"#,
        r#"[{"id":1,"name":"\x"}]"#,
    ];
    for text in texts {
        assert_eq!(parse(text), None, "{text}");
    }
}
