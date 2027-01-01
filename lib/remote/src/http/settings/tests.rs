use super::{FollowRedirects, Settings};
use crate::{Environment, RemoteError, RemoteUrl};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// The settings for a URL in a repository with some configuration.
fn try_settings(
    config: &[(&str, &str)],
    variables: &[(&str, &str)],
    url: &str,
) -> Result<Settings, RemoteError> {
    let fixture = Fixture::new();
    for (key, value) in config {
        fixture.git(["config", "--add", key, value]);
    }
    let repository = gitgrs_git::Repository::open(fixture.path())?;
    let environment = variables.iter().copied().collect::<Environment>();
    Settings::new(&repository.local(), &environment, &RemoteUrl::parse(url)?)
}

fn settings(config: &[(&str, &str)], variables: &[(&str, &str)], url: &str) -> Settings {
    try_settings(config, variables, url).expect("valid settings")
}

fn headers(settings: &Settings) -> Vec<(&str, &str)> {
    let headers = settings.extra_headers.iter();
    headers
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

#[test]
fn a_section_applies_to_the_urls_below_its_own() {
    let config = [
        ("http.https://host/a/b.extraHeader", "X: closest"),
        ("http.https://host/a.extraHeader", "X: closer"),
        ("http.extraHeader", "X: everywhere"),
        ("http.https://*.host.extraHeader", "X: one level"),
        ("http.https://someone@host.extraHeader", "X: someone"),
        ("http.http://host.extraHeader", "X: other scheme"),
        ("http.https://host:444.extraHeader", "X: other port"),
    ];
    let values = |url| {
        let settings = settings(&config, &[], url);
        headers(&settings)
            .into_iter()
            .map(|(_, value)| value.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        values("https://host/a/b"),
        ["everywhere", "closer", "closest"],
    );
    assert_eq!(values("https://host/a/bc"), ["everywhere", "closer"]);
    assert_eq!(values("https://HOST:443/"), ["everywhere"]);
    assert_eq!(values("https://x.host/"), ["everywhere", "one level"]);
    assert_eq!(values("https://x.y.host/"), ["everywhere"]);
    assert_eq!(values("https://someone@host/"), ["everywhere", "someone"]);
}

#[test]
fn an_empty_header_drops_the_ones_before_it() {
    let config = [
        ("http.extraHeader", "A: 1"),
        ("http.extraHeader", ""),
        ("http.extraHeader", "B:  2 "),
        ("http.extraHeader", "not a header"),
    ];
    let settings = settings(&config, &[], "https://host/");
    assert_eq!(headers(&settings), [("B", "2")]);
}

/// The URI of the proxy for a URL, if it has one.
fn proxy(config: &[(&str, &str)], variables: &[(&str, &str)], url: &str) -> Option<String> {
    let settings = settings(config, variables, url);
    let proxy = settings.config.proxy()?;
    Some(format!("{}:{}", proxy.host(), proxy.port()))
}

#[test]
fn the_configured_proxy_comes_before_that_of_the_environment() {
    let variables = [
        ("http_proxy", "http://plain:1"),
        ("HTTP_PROXY", "http://from-a-cgi-request:9"),
        ("https_proxy", "http://secure:2"),
    ];
    let of_url = |config: &[_], url| proxy(config, &variables, url);
    assert_eq!(of_url(&[], "http://host/").as_deref(), Some("plain:1"));
    assert_eq!(of_url(&[], "https://host/").as_deref(), Some("secure:2"));
    let configured = [("http.proxy", "http://user:secret@configured:3")];
    let found = of_url(&configured, "https://host/");
    assert_eq!(found.as_deref(), Some("configured:3"));
    assert_eq!(of_url(&[("http.proxy", "")], "https://host/"), None);
    assert_eq!(proxy(&[], &variables[1..2], "http://host/"), None);
}

#[test]
fn a_proxy_with_a_bad_address_is_an_error_that_does_not_show_its_password() {
    let config = [("http.proxy", "nonsense://user:secret@host:1")];
    let error = try_settings(&config, &[], "https://host/").err();
    let error = error.expect("not a proxy").to_string();
    assert!(!error.contains("secret"), "{error}");
}

#[test]
fn redirects_are_followed_unless_the_configuration_says_otherwise() {
    for (value, expected) in [
        ("initial", FollowRedirects::Initial),
        ("true", FollowRedirects::Initial),
        ("false", FollowRedirects::Never),
    ] {
        let settings = settings(&[("http.followRedirects", value)], &[], "https://host/");
        assert_eq!(settings.follow_redirects, expected, "{value}");
    }
}

#[test]
fn certificates_are_checked_unless_the_configuration_says_otherwise() {
    let verifies = |config: &[_], variables: &[_]| {
        let settings = settings(config, variables, "https://host/");
        !settings.config.tls_config().disable_verification()
    };
    assert!(verifies(&[], &[]));
    assert!(verifies(&[("http.https://other/.sslVerify", "false")], &[]));
    assert!(!verifies(&[("http.https://host/.sslVerify", "false")], &[]));
    assert!(!verifies(&[], &[("GIT_SSL_NO_VERIFY", "1")]));
}
