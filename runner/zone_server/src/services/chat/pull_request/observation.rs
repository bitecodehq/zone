use abnegate_vcs::{BranchName, CommitSha, IssueComment, MergeMethod};

use super::status::Status;

/// A pull request as GitHub described it, with what changing it takes.
pub struct Observation {
    pub status: Status,
    pub node_id: String,
    pub head: CommitSha,
    pub branch: BranchName,
    pub methods: Vec<MergeMethod>,
    /// Its conversation, which is where a review bot summarises a head, unless
    /// this reading did not ask for it or GitHub could not list it.
    pub comments: Option<Vec<IssueComment>>,
}
