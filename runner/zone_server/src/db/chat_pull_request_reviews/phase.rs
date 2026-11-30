use serde::Serialize;

/// Where Zone's independent review of one head of a chat's pull request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The head's checks passed, and a review bot still has its grace to speak.
    Waiting,
    /// A review bot summarised this head, so its review stands and Zone's never runs.
    Bot,
    Reviewing,
    Reviewed,
    /// The review could not reach a verdict, so the head stays unreviewed.
    Failed,
}

impl Phase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Bot => "bot",
            Self::Reviewing => "reviewing",
            Self::Reviewed => "reviewed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [
            Self::Waiting,
            Self::Bot,
            Self::Reviewing,
            Self::Reviewed,
            Self::Failed,
        ]
        .into_iter()
        .find(|phase| phase.as_str() == value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_phase_reads_back_as_itself() {
        for phase in [
            Phase::Waiting,
            Phase::Bot,
            Phase::Reviewing,
            Phase::Reviewed,
            Phase::Failed,
        ] {
            assert_eq!(Phase::parse(phase.as_str()), Some(phase));
        }
        assert_eq!(Phase::parse("approved"), None);
    }
}
