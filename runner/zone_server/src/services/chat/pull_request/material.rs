use abnegate_secret::SecretValue;
use abnegate_vcs::{ChangedFile, PullRequestDetail, PullRequestReference, PullRequestService};

/// What a review of one head reads: the pull request at that head, the start
/// of its diff, the files it changes, and the token its tools read them with.
pub struct Material {
    pub service: PullRequestService,
    pub reference: PullRequestReference,
    pub token: SecretValue,
    pub pull: PullRequestDetail,
    pub diff: String,
    pub files: Vec<ChangedFile>,
}
