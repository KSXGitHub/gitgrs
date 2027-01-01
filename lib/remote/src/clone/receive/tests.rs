use super::remote_name;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

#[test]
fn a_remote_is_called_what_the_configuration_says() {
    let fixture = Fixture::new();
    let name = || {
        let repository = gix::open(fixture.path()).expect("open the repository");
        remote_name(&repository)
            .map(|name| name.to_string())
            .map_err(|error| error.to_string())
    };
    assert_eq!(name(), Ok("origin".to_owned()));
    fixture.git(["config", "clone.defaultRemoteName", "upstream"]);
    assert_eq!(name(), Ok("upstream".to_owned()));
    fixture.git(["config", "clone.defaultRemoteName", "my remote"]);
    let problem = "clone.defaultRemoteName: “my remote” is not a valid name";
    assert_eq!(name(), Err(problem.to_owned()));
}
