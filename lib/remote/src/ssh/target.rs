use super::config::Settings;
use crate::{Environment, RemoteError, RemoteResult, RemoteUrl, socket::Address};
use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use rustix::{process::getuid, system::uname};
use std::path::{Path, PathBuf};

const DEFAULT_PORT: u16 = 22;

/// The private keys that are tried without any configuration.
const DEFAULT_KEYS: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];

/// One SSH server, and what the `ssh_config` files say about it.
pub(super) struct Target {
    /// The name that the user wrote, which the configuration can turn into
    /// another one.
    name: String,
    pub url: RemoteUrl,
    pub address: Address,
    pub user: String,
    settings: Settings,
    environment: Environment,
}

/// The host that the configuration has for the one in a URL.
pub(crate) fn host_of(url: &RemoteUrl, environment: &Environment) -> String {
    let name = url.host();
    Settings::of_host(environment, name, url.inner().user()).host_name(name)
}

/// What to do about a server whose key is not known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum UnknownHost {
    Ask,
    Accept,
    Refuse,
}

impl Target {
    pub(super) fn new(url: RemoteUrl, environment: &Environment) -> RemoteResult<Self> {
        let name = url.host().to_owned();
        let user = url.inner().user();
        let settings = Settings::of_host(environment, &name, user);
        let host = settings.host_name(&name);
        let port = url
            .inner()
            .port
            .or_else(|| settings.first("port")?.parse().ok());
        let user = user
            .or_else(|| settings.first("user"))
            .or_else(|| local_user(environment))
            .ok_or_else(|| RemoteError::Ssh {
                reason: format!("no user name is known for {name}. Write it in the URL"),
            })?
            .to_owned();
        Ok(Self {
            address: Address {
                host,
                port: port.unwrap_or(DEFAULT_PORT),
            },
            url,
            name,
            user,
            settings,
            environment: environment.clone(),
        })
    }

    /// The servers to go through in order to reach this one. The user's
    /// configuration says how to reach the first of them in turn.
    pub(super) fn jumps(&self) -> RemoteResult<Vec<Self>> {
        if let Some(command) = self.settings.first("proxycommand")
            && command != "none"
        {
            return Err(RemoteError::Ssh {
                reason: format!(
                    "the configuration of {} uses ProxyCommand, which is not supported. \
                     ProxyJump is",
                    self.name,
                ),
            });
        }
        let jumps = self.jump_hosts();
        if jumps.is_empty() {
            return Ok(Vec::new());
        }
        jumps
            .split(',')
            .map(|jump| {
                let server = jump.trim().trim_start_matches("ssh://");
                let url = RemoteUrl::parse(format!("ssh://{server}/"))?;
                Self::new(url, &self.environment)
            })
            .collect()
    }

    /// The name of this server in a `known_hosts` file.
    pub(super) fn known_as(&self) -> String {
        if let Some(alias) = self.key_alias() {
            return alias.to_owned();
        }
        match &self.address {
            Address { host, port } if *port == DEFAULT_PORT => host.clone(),
            Address { host, port } => format!("[{host}]:{port}"),
        }
    }

    /// The name without the port, where the one in a `known_hosts` file has it.
    pub(super) fn known_without_port(&self) -> Option<&str> {
        let Address { host, port } = &self.address;
        let has_port = *port != DEFAULT_PORT && self.key_alias().is_none();
        has_port.then_some(host)
    }

    /// The `known_hosts` files, starting with the one that new keys go to.
    pub(super) fn known_hosts_files(&self) -> Vec<PathBuf> {
        let defaults = |names: [&str; 2]| names.map(str::to_owned).to_vec();
        let of_user = self
            .settings
            .all("userknownhostsfile")
            .next()
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| defaults(["~/.ssh/known_hosts", "~/.ssh/known_hosts2"]));
        let of_system = self
            .settings
            .all("globalknownhostsfile")
            .next()
            .map(<[String]>::to_vec)
            .unwrap_or_else(|| defaults(["/etc/ssh/ssh_known_hosts", "/etc/ssh/ssh_known_hosts2"]));
        of_user
            .iter()
            .chain(&of_system)
            .filter(|file| *file != "none")
            .filter_map(|file| self.path(file))
            .collect()
    }

    pub(super) fn unknown_host(&self) -> UnknownHost {
        let setting = self.settings.first("stricthostkeychecking");
        match setting.map(str::to_ascii_lowercase).as_deref() {
            Some("yes") => UnknownHost::Refuse,
            Some("no" | "off" | "accept-new") => UnknownHost::Accept,
            _ => UnknownHost::Ask,
        }
    }

    pub(super) fn hashes_known_hosts(&self) -> bool {
        self.settings.is_on("hashknownhosts")
    }

    pub(super) fn identity_files(&self) -> Vec<PathBuf> {
        let configured = self
            .settings
            .all("identityfile")
            .filter_map(<[String]>::first)
            .collect::<Vec<_>>();
        if configured.is_empty() {
            let directory = self.environment.home().map(|home| home.join(".ssh"));
            return directory
                .map(|directory| DEFAULT_KEYS.map(|name| directory.join(name)).to_vec())
                .unwrap_or_default();
        }
        configured
            .into_iter()
            .filter(|file| *file != "none")
            .filter_map(|file| self.path(file))
            .collect()
    }

    /// Whether the keys of the agent that are not among the identity files are
    /// left out.
    pub(super) fn uses_identity_files_only(&self) -> bool {
        self.settings.is_on("identitiesonly")
    }

    /// The socket of the agent.
    pub(super) fn agent(&self) -> Option<PathBuf> {
        let from_environment = || self.environment.get("SSH_AUTH_SOCK").map(PathBuf::from);
        match self.settings.first("identityagent") {
            None | Some("SSH_AUTH_SOCK") => from_environment(),
            Some("none") => None,
            Some(path) => match path.strip_prefix('$') {
                Some(variable) if !variable.starts_with('{') => {
                    self.environment.get(variable).map(PathBuf::from)
                }
                _ => self.path(path),
            },
        }
    }

    /// The value of `ProxyJump`, or an empty string.
    fn jump_hosts(&self) -> &str {
        let jumps = self.settings.first("proxyjump");
        jumps.filter(|jumps| *jumps != "none").unwrap_or_default()
    }

    /// The name that the host goes by in the `known_hosts` files, if it has one of its own.
    fn key_alias(&self) -> Option<&str> {
        self.settings.first("hostkeyalias")
    }

    /// What tells this connection apart from others, for a path.
    fn connection_hash(&self) -> String {
        let Address { host, port } = &self.address;
        let parts = [
            &local_host(),
            host,
            &port.to_string(),
            &self.user,
            self.jump_hosts(),
        ];
        let hash = digest(&SHA1_FOR_LEGACY_USE_ONLY, parts.concat().as_bytes());
        hash.as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// A path from the configuration, unless it refers to something that is not
    /// there.
    fn path(&self, text: &str) -> Option<PathBuf> {
        let expanded = self.expand(text)?;
        match expanded.strip_prefix("~/") {
            Some(below_home) => Some(self.environment.home()?.join(below_home)),
            None => Some(Path::new(&expanded).to_path_buf()),
        }
    }

    /// Replace each `%` token and each `${variable}`.
    fn expand(&self, text: &str) -> Option<String> {
        let mut expanded = String::new();
        let mut rest = text;
        while let Some((plain, token)) = take_plain(rest) {
            expanded.push_str(plain);
            let (value, after) = match token {
                Token::Percent(letter, after) => (self.token(letter)?, after),
                Token::Variable(name, after) => (self.environment.text(name)?.to_owned(), after),
            };
            expanded.push_str(&value);
            rest = after;
        }
        expanded.push_str(rest);
        Some(expanded)
    }

    fn token(&self, letter: char) -> Option<String> {
        match letter {
            '%' => Some("%".to_owned()),
            'C' => Some(self.connection_hash()),
            'd' => self.environment.text("HOME").map(str::to_owned),
            'h' => Some(self.address.host.clone()),
            'i' => Some(getuid().as_raw().to_string()),
            'j' => Some(self.jump_hosts().to_owned()),
            'k' => Some(self.key_alias().unwrap_or(&self.name).to_owned()),
            'l' => Some(local_host()),
            'L' => local_host().split('.').next().map(str::to_owned),
            'n' => Some(self.name.clone()),
            'p' => Some(self.address.port.to_string()),
            'r' => Some(self.user.clone()),
            'u' => local_user(&self.environment).map(str::to_owned),
            _ => None,
        }
    }
}

fn local_host() -> String {
    uname().nodename().to_string_lossy().into_owned()
}

fn local_user(environment: &Environment) -> Option<&str> {
    environment
        .text("USER")
        .or_else(|| environment.text("LOGNAME"))
}

/// Something to replace, and the text after it.
enum Token<'a> {
    Percent(char, &'a str),
    Variable(&'a str, &'a str),
}

/// The text before the next token, and the token.
fn take_plain(input: &str) -> Option<(&str, Token<'_>)> {
    input.char_indices().find_map(|(start, _)| {
        let (plain, rest) = input.split_at_checked(start)?;
        take_token(rest).map(|token| (plain, token))
    })
}

fn take_token(input: &str) -> Option<Token<'_>> {
    if let Some(rest) = input.strip_prefix('%') {
        let mut rest = rest.chars();
        return rest
            .next()
            .map(|letter| Token::Percent(letter, rest.as_str()));
    }
    input
        .strip_prefix("${")
        .and_then(|rest| rest.split_once('}'))
        .map(|(name, rest)| Token::Variable(name, rest))
}

#[cfg(test)]
mod tests;
