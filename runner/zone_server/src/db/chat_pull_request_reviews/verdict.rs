use serde::Serialize;

use crate::workers::auto_project::review::Outcome;

/// What a finished review of one head decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approve,
    RequestChanges,
}

impl Verdict {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::RequestChanges => "request_changes",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Approve, Self::RequestChanges]
            .into_iter()
            .find(|verdict| verdict.as_str() == value)
    }
}

impl From<Outcome> for Verdict {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Approve => Self::Approve,
            Outcome::RequestChanges => Self::RequestChanges,
        }
    }
}
