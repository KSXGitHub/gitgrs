use super::User;
use pretty_assertions::assert_eq;
use std::path::Path;

#[test]
fn the_home_directory_is_a_tilde() {
    let user = User {
        home: "/home/me".into(),
        config_file: None,
        trash: None,
        dictionaries: gitgrs_spelling::Places::default(),
    };
    for (path, text) in [
        ("/home/me", "~"),
        ("/home/me/src/a", "~/src/a"),
        ("/home/mercy", "/home/mercy"),
        ("/", "/"),
    ] {
        assert_eq!(user.abbreviate(Path::new(path)), text);
        assert_eq!(user.expand(text), Path::new(path));
    }
    assert_eq!(user.expand("src"), Path::new("/home/me/src"));
    assert_eq!(user.expand("~mercy"), Path::new("/home/me/~mercy"));
}
