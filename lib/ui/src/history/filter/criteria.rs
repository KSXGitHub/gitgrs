use crate::dialog::NameDraft;
use bstr::BString;
use gitgrs_git::{PathFilter, Range, RangeKind};
use gitgrs_history::{CommitFilter, PersonPattern};
use gitgrs_text::{InvalidDate, ZonedDateTime, parse_date};

/// What an empty end of a range stands for, as it does for git.
pub(crate) const OPEN_END: &str = "HEAD";

/// What the user has entered.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Criteria {
    pub(crate) only_labelled: bool,
    pub(crate) paths: NameDraft,
    /// Keep the paths and `only_labelled` in the configuration of the repository.
    pub(crate) is_kept: bool,
    pub(crate) dates: [DateBound; 2],
    pub(crate) author: String,
    pub(crate) committer: String,
    pub(crate) left: String,
    pub(crate) dots: Dots,
    pub(crate) right: String,
    pub(crate) with_merge_bases: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct DateBound {
    pub(crate) kind: DateKind,
    pub(crate) text: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum DateKind {
    #[default]
    None,
    Since,
    Until,
}

/// What is between the ends of a range.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Dots {
    #[default]
    None,
    Two,
    Three,
}

impl DateKind {
    pub(crate) const ALL: [Self; 3] = [Self::None, Self::Since, Self::Until];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::None => "any time",
            Self::Since => "since",
            Self::Until => "until",
        }
    }
}

impl Dots {
    pub(crate) const ALL: [Self; 3] = [Self::None, Self::Two, Self::Three];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Two => "..",
            Self::Three => "...",
        }
    }
}

impl DateBound {
    /// The time that is meant, or nothing if every time will do.
    pub(crate) fn seconds(&self, now: &ZonedDateTime) -> Result<Option<i64>, InvalidDate> {
        if self.kind == DateKind::None || self.text.trim().is_empty() {
            return Ok(None);
        }
        parse_date(&self.text, now).map(Some)
    }
}

impl Criteria {
    pub(crate) fn leaves_out(&self) -> bool {
        let has_date = self.dates.iter().any(|date| {
            let has_text = !date.text.trim().is_empty();
            date.kind != DateKind::None && has_text
        });
        let texts = [&self.paths.text, &self.author, &self.committer];
        let has_text = texts.iter().any(|text| !text.trim().is_empty());
        self.only_labelled || has_date || has_text || self.range().is_some()
    }

    /// Whether something differs that is typed rather than clicked.
    pub(crate) fn differs_in_text(&self, other: &Self) -> bool {
        let texts = |criteria: &Self| {
            let [first, second] = &criteria.dates;
            [
                criteria.paths.text.clone(),
                criteria.author.clone(),
                criteria.committer.clone(),
                criteria.left.clone(),
                criteria.right.clone(),
                first.text.clone(),
                second.text.clone(),
            ]
        };
        texts(self) != texts(other)
    }

    /// Everything but the labels, which only the list has.
    pub(crate) fn filter(&self, now: &ZonedDateTime) -> CommitFilter {
        let bounds = |kind: DateKind| {
            let dates = self.dates.iter().filter(move |date| date.kind == kind);
            dates.filter_map(|date| date.seconds(now).ok()?)
        };
        CommitFilter {
            decorated: None,
            paths: PathFilter::parse(self.paths.name()),
            since: bounds(DateKind::Since).max(),
            until: bounds(DateKind::Until).min(),
            author: PersonPattern::new(self.author.trim()),
            committer: PersonPattern::new(self.committer.trim()),
        }
    }

    /// The range, if one of its ends is there. The other one is [`OPEN_END`] if it is empty.
    pub(crate) fn range(&self) -> Option<Range> {
        let kind = match self.dots {
            Dots::None => return None,
            Dots::Two => RangeKind::Difference,
            Dots::Three => RangeKind::Symmetric {
                with_merge_bases: self.with_merge_bases,
            },
        };
        let ends = [self.left.trim(), self.right.trim()];
        if ends == ["", ""] {
            return None;
        }
        let [left, right] = ends.map(|end| if end.is_empty() { OPEN_END } else { end });
        Some(Range {
            left: left.into(),
            right: right.into(),
            kind,
        })
    }

    /// What has to change in the configuration, given what it was made from.
    pub(crate) fn configuration(&self, before: &Self) -> Vec<(&'static str, BString)> {
        let paths = |criteria: &Self| criteria.is_kept.then(|| criteria.paths.name());
        let labels = |criteria: &Self| criteria.is_kept && criteria.only_labelled;
        let flag = |is_on: bool| BString::from(if is_on { "true" } else { "" });
        let mut changes = Vec::new();
        if self.is_kept != before.is_kept {
            let key = "gitg.filter.path-use-repo-config";
            changes.push((key, flag(self.is_kept)));
        }
        if paths(self) != paths(before) {
            let paths = paths(self).unwrap_or_default();
            changes.push(("gitg.filter.path", paths));
        }
        if labels(self) != labels(before) {
            changes.push(("gitg.filter.decorated", flag(labels(self))));
        }
        changes
    }
}
