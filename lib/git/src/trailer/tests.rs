use super::trailer_people;
use pretty_assertions::assert_eq;

/// The names and the addresses, after a check of where the names are.
fn people(message: &str) -> Vec<(String, String)> {
    let people = trailer_people(message).into_iter();
    let check = |person: super::TrailerPerson| {
        assert_eq!(message.get(person.range), Some(person.name.as_str()));
        (person.name, person.email)
    };
    people.map(check).collect()
}

fn pair(name: &str, email: &str) -> (String, String) {
    (name.to_owned(), email.to_owned())
}

#[test]
fn every_trailer_with_a_name_and_an_address_counts() {
    let message = "Why it is so.\n\n\
         Co-Authored-By: Ada  Lovelace <ada@a.dev>\n\
         Acked-by:Zoë <zoe@a.dev>  \r\n\
         Signed-off-by: Ada <ada@a.dev>\n\
         reviewed-by : ada-x_ <a+b@a.dev>\n\
         Session: https://a.dev/<x@y>/z\n\
         Fixes: <nobody@a.dev>\n\
         Helped-by: Somebody <not an address>\n\
         X-Odd: A <b> <c@a.dev>\n\
         See also: Eve <eve@a.dev>\n";
    assert_eq!(
        people(message),
        [
            pair("Ada  Lovelace", "ada@a.dev"),
            pair("Zoë", "zoe@a.dev"),
            pair("Ada", "ada@a.dev"),
            pair("ada-x_", "a+b@a.dev"),
            pair("A <b>", "c@a.dev"),
        ],
    );
}

#[test]
fn what_is_outside_of_the_last_trailers_does_not_count() {
    let trailer = "Signed-off-by: Ada <ada@a.dev>";
    for message in [
        "Thanks to Ada <ada@a.dev>.".to_owned(),
        format!("{trailer}\n\nMore of the text"),
        format!("{trailer}\nReviewed-by: Bob <bob@a.dev>\n\nThis says: why\nand more of it"),
        String::new(),
    ] {
        assert_eq!(people(&message), [], "{message}");
    }
    let both = format!("Acked-by: Bob <bob@a.dev>\n\n{trailer}\n(cherry picked from commit 0)\n");
    assert_eq!(people(&both), [pair("Ada", "ada@a.dev")]);
}
