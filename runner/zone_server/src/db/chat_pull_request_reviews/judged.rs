use crate::db::auto_projects::Finding;

use super::verdict::Verdict;

/// A review that reached its verdict, ready to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub reviewer: String,
    pub verdict: Verdict,
    pub summary: String,
    pub findings: Vec<Finding>,
}
