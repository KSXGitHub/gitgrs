use bstr::{BStr, BString, ByteSlice};
use derive_more::Display;
use gitgrs_git::{CommitId, RefName};

/// Something that a command can name as `$name` or `${name}`.
#[derive(Clone, Copy, Debug, Display, Eq, PartialEq)]
#[display(rename_all = "snake_case")]
pub(crate) enum Placeholder {
    /// The full name of a ref.
    Name,
    Shortname,
    RemoteName,
    RemoteBranch,
    Sha,
    /// What the user enters.
    Input,
    /// Nothing, once the user has agreed.
    Question,
}

impl Placeholder {
    /// The placeholder of a name. A dash counts as an underscore.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name.replace('-', "_").as_str() {
            "name" => Self::Name,
            "shortname" => Self::Shortname,
            "remote_name" => Self::RemoteName,
            "remote_branch" => Self::RemoteBranch,
            "sha" => Self::Sha,
            "question" => Self::Question,
            "input" => Self::Input,
            // The manual of Gitg has `$input_ref` in an example.
            _ if name.starts_with("input_") && !name.contains('-') => Self::Input,
            _ => return None,
        })
    }

    /// Whether the value comes from a repository, and so perhaps from somebody else.
    pub(crate) fn is_foreign(self) -> bool {
        !matches!(self, Self::Input | Self::Question)
    }
}

/// What the placeholders of a command stand for.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Values {
    name: BString,
    shortname: BString,
    remote_name: BString,
    remote_branch: BString,
    sha: BString,
    input: BString,
}

impl Values {
    /// Those of a ref. `remote` is the name of the remote that it belongs to and the name that
    /// the branch has there.
    #[must_use]
    pub fn of_ref(name: &RefName, remote: Option<(&BStr, &BStr)>) -> Self {
        let (remote_name, remote_branch) = remote.unwrap_or_default();
        Self {
            name: name.as_bstr().to_owned(),
            shortname: name.short().to_owned(),
            remote_name: remote_name.to_owned(),
            remote_branch: remote_branch.to_owned(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn of_commit(commit: CommitId) -> Self {
        Self {
            sha: commit.to_string().into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_input(self, input: &str) -> Self {
        Self {
            input: input.into(),
            ..self
        }
    }

    pub(crate) fn get(&self, placeholder: Placeholder) -> &BStr {
        match placeholder {
            Placeholder::Name => self.name.as_bstr(),
            Placeholder::Shortname => self.shortname.as_bstr(),
            Placeholder::RemoteName => self.remote_name.as_bstr(),
            Placeholder::RemoteBranch => self.remote_branch.as_bstr(),
            Placeholder::Sha => self.sha.as_bstr(),
            Placeholder::Input => self.input.as_bstr(),
            Placeholder::Question => BStr::new(b""),
        }
    }

    /// The values as environment variables, which is how a script gets them.
    pub(crate) fn variables(&self) -> impl Iterator<Item = (String, &BStr)> {
        let placeholders = [
            Placeholder::Name,
            Placeholder::Shortname,
            Placeholder::RemoteName,
            Placeholder::RemoteBranch,
            Placeholder::Sha,
            Placeholder::Input,
        ];
        placeholders
            .into_iter()
            .map(|one| (one.to_string(), self.get(one)))
    }
}
