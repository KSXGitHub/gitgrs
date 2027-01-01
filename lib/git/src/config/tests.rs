use crate::{ConfigGroup, Repository};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn groups(config: &str, prefix: &str) -> Vec<ConfigGroup> {
    let fixture = Fixture::new();
    let mut text = fixture.read(".git/config");
    text.extend(config.bytes());
    fixture.write(".git/config", text);
    let repository = Repository::open(fixture.path()).unwrap();
    repository.config_groups(prefix)
}

#[test]
fn every_spelling_of_a_section_counts() {
    for header in [
        r#"[gitg "actions.reference.one"]"#,
        r#"[gitg.actions.reference "one"]"#,
        r#"[Gitg.Actions "reference.one"]"#,
        "[gitg.actions.reference.one]",
    ] {
        let config = format!("{header}\n\tname = Some Name\n");
        let groups = groups(&config, "gitg.actions.reference");
        assert_eq!(groups.len(), 1, "{header}");
        assert_eq!(groups[0].name, "one");
        assert_eq!(groups[0].text("name").unwrap(), "Some Name");
    }
}

#[test]
fn groups_keep_their_order_and_the_last_value_wins() {
    let config = r#"
        [gitg "link.zebra"]
            regexp = first
            color = red
        [gitg "link.ant"]
            regexp = ant
        [gitg "link.zebra"]
            Regexp = second
        [gitg "link-other.group"]
            regexp = other
        [gitg "link."]
            regexp = nameless
    "#;
    let groups = groups(config, "gitg.link");
    let names: Vec<_> = groups.iter().map(|group| group.name.to_string()).collect();
    assert_eq!(names, ["zebra", "ant"]);
    assert_eq!(groups[0].text("regexp").unwrap(), "second");
    assert_eq!(groups[0].text("color").unwrap(), "red");
    assert_eq!(groups[1].text("color"), None);
}

#[test]
fn a_boolean_can_be_written_in_every_way_of_git() {
    let config = r#"
        [gitg "a.b"]
            bare
            on = yes
            off = 0
            command = test -e file
    "#;
    let groups = groups(config, "gitg.a");
    let flags = ["bare", "on", "off", "command", "absent"].map(|key| groups[0].flag(key));
    assert_eq!(flags, [Some(true), Some(true), Some(false), None, None]);
}
