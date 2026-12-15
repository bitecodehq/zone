//! Zone's independent review of every head of a chat's pull request that no
//! review bot summarised.
//!
//! What acts is a status read, as with auto-fix. A read that finds a head's
//! checks passing records the head; once a review bot has had its grace to
//! summarise it and has not, the head is claimed and one review of it runs in
//! the background, through the same lineup, admission and outage handling the
//! auto-project pipeline reviews its own changes with. The head is held back
//! from merging until that review approves and finds nothing.

use std::time::Duration;

use abnegate_secret::SecretValue;
use abnegate_vcs::{
    ChangedFile, CommitSha, IssueComment, PullRequestError, PullRequestReference,
    PullRequestService,
};
use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

use super::checks::Checks;
use super::error::Error;
use super::material::Material;
use super::review::Review;
use super::status::Status;
use crate::config::AutoProjectConfig;
use crate::db::DbResult;
use crate::db::chat_pull_request_reviews::{self, Judged, Phase, ReviewRow};
use crate::db::chat_pull_requests::PullRequestRow;
use crate::db::github_apps;
use crate::services::chat::notice;
use crate::services::github::readiness::{ReviewComment, ReviewSignals};
use crate::services::policy::{Background, Subject};
use crate::state::AppState;
use crate::workers::auto_project::pipeline::{Attempt, Next, recover};
use crate::workers::auto_project::review::chunks::{self, NOT_ACCEPTABLE};
use crate::workers::auto_project::review::model::{self, Author, Unavailable, Venue};
use crate::workers::auto_project::review::outage::Outages;
use crate::workers::auto_project::review::{self, Assignment, ReviewRequest};

/// What a chat message a review wrote says it came from.
pub const PULL_REQUEST_REVIEW: &str = "pull_request_review";

/// The account GitHub Actions workflows comment as.
const WORKFLOWS: &str = "github-actions";

/// Bytes of diff one review reads, as many as the pipeline shows its own.
const DIFF_BYTES: usize = 60_000;

/// Reviews one head's diff may be split across when it is larger than one of
/// them reads, as many as the pipeline allows its own.
const DIFF_PARTS: usize = 8;

/// How often a running review says it is still running.
const HEARTBEAT: Duration = Duration::from_secs(30);

/// How long a review waits before asking a reviewer that did not answer again,
/// standing in for the pipeline's tick.
const UNANSWERED: Duration = Duration::from_secs(30);

/// What the reviewer is told the change was asked to do: a chat's request is
/// a conversation, not a brief, so the pull request has to speak for itself.
const ASSIGNMENT: &str = "An agent in a Zone chat opened this pull request. Judge the change on \
     its own merits, against what its title and description say it does.";

/// Zone's review of `head`, the head `status` was read at, starting it when
/// the head is due one. `comments` are the pull request's conversation, or
/// `None` when GitHub could not list them, in which case whether a bot
/// reviewed the head is unknown and nothing starts.
///
/// `None` when the review is turned off or the pull request is not open.
/// Never fails the status read that called it: a review whose state cannot be
/// read is taken as not having cleared the head.
pub async fn consider(
    state: &AppState,
    workspace_id: Uuid,
    row: &PullRequestRow,
    status: &Status,
    head: &CommitSha,
    comments: Option<&[IssueComment]>,
) -> Option<Review> {
    let config = &state.config().auto;
    if !config.chat_review || !status.open() {
        return None;
    }
    match due(state.db(), config, row.id, status, head.as_str(), comments).await {
        Ok((review, claimed)) => {
            if let Some(claimed) = claimed {
                spawn(state, workspace_id, row, claimed);
            }
            Some(review)
        }
        Err(error) => {
            tracing::warn!(pull_request = %row.id, %error, "could not read the review of a pull request's head");
            Some(Review::unreviewed())
        }
    }
}

/// Zone's review of `head`, as far as it has got, without starting one.
pub async fn read(
    state: &AppState,
    row: &PullRequestRow,
    status: &Status,
    head: &CommitSha,
) -> Option<Review> {
    if !state.config().auto.chat_review || !status.open() {
        return None;
    }
    match chat_pull_request_reviews::get(state.db(), row.id, head.as_str()).await {
        Ok(found) => Some(found.map_or_else(Review::unreviewed, Review::from)),
        Err(error) => {
            tracing::warn!(pull_request = %row.id, %error, "could not read the review of a pull request's head");
            Some(Review::unreviewed())
        }
    }
}

/// The review of `head`, and the row this call claimed for a review to run,
/// when it is the one that claimed it.
async fn due(
    pool: &PgPool,
    config: &AutoProjectConfig,
    pull_request_id: Uuid,
    status: &Status,
    head: &str,
    comments: Option<&[IssueComment]>,
) -> DbResult<(Review, Option<ReviewRow>)> {
    if status.checks != Checks::Passing {
        let found = chat_pull_request_reviews::get(pool, pull_request_id, head).await?;
        return Ok((found.map_or_else(Review::unreviewed, Review::from), None));
    }
    let bot = match comments {
        Some(comments) => Some(summarised(comments, head, &own(pool).await?)),
        None => None,
    };
    let sighted =
        chat_pull_request_reviews::sight(pool, pull_request_id, head, bot == Some(true)).await?;
    let claimable = match sighted.phase() {
        Phase::Waiting => bot == Some(false),
        Phase::Reviewing => true,
        Phase::Failed => sighted.retries(),
        Phase::Bot | Phase::Reviewed => false,
    };
    if !claimable {
        return Ok((Review::from(sighted), None));
    }
    let grace = Duration::from_secs(config.bot_review_grace_secs);
    Ok(
        match chat_pull_request_reviews::claim(pool, pull_request_id, head, grace).await? {
            Some(claimed) => (Review::from(claimed.clone()), Some(claimed)),
            None => (Review::from(sighted), None),
        },
    )
}

/// The bot accounts whose word on a head never stands for a review: this
/// deployment's own Apps, which a chat's agent writes through, and workflows,
/// which the change under review can itself define.
async fn own(pool: &PgPool) -> DbResult<Vec<String>> {
    let mut accounts = github_apps::slugs(pool).await?;
    accounts.push(WORKFLOWS.to_string());
    Ok(accounts)
}

fn account(login: &str) -> &str {
    login.strip_suffix("[bot]").unwrap_or(login)
}

/// Whether a review bot other than the `excluded` accounts left a summary of
/// `head` in `comments`.
fn summarised(comments: &[IssueComment], head: &str, excluded: &[String]) -> bool {
    let evidence: Vec<ReviewComment> = comments
        .iter()
        .filter(|comment| {
            !excluded
                .iter()
                .any(|excluded| excluded.eq_ignore_ascii_case(account(&comment.author)))
        })
        .map(|comment| ReviewComment {
            id: comment.id,
            author: comment.author.clone(),
            body: comment.body.clone(),
            url: comment.url.clone(),
            created_at: comment.created_at.clone(),
        })
        .collect();
    ReviewSignals::recognized()
        .findings(&evidence)
        .iter()
        .any(|finding| {
            finding
                .summary
                .reviewed_commit
                .as_ref()
                .is_some_and(|commit| commit.as_str().eq_ignore_ascii_case(head))
        })
}

fn spawn(state: &AppState, workspace_id: Uuid, row: &PullRequestRow, claimed: ReviewRow) {
    let state = state.clone();
    let row = row.clone();
    tokio::spawn(async move { run(&state, workspace_id, &row, claimed).await });
}

/// Runs the review `claimed` holds, records how it ended, and says so in the
/// chat. A review that loses its claim stops without recording anything.
async fn run(state: &AppState, workspace_id: Uuid, row: &PullRequestRow, claimed: ReviewRow) {
    let pool = state.db();
    let outcome = tokio::select! {
        outcome = review(state, workspace_id, row, &claimed) => outcome,
        () = heartbeat(pool, claimed.id) => return,
    };
    let settled = match outcome {
        Ok(judged) => chat_pull_request_reviews::finish(pool, claimed.id, &judged).await,
        Err(reason) => {
            tracing::warn!(pull_request = %row.id, head = %claimed.head, reason, "a pull request's review reached no verdict");
            chat_pull_request_reviews::fail(pool, claimed.id, &reason).await
        }
    };
    state.pull_request_statuses().forget(row.id);
    match settled {
        Ok(Some(settled)) => announce(state, row, &settled).await,
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(pull_request = %row.id, %error, "could not record a pull request's review");
        }
    }
}

/// Beats for the review `id` until it is no longer running.
async fn heartbeat(pool: &PgPool, id: Uuid) {
    loop {
        tokio::time::sleep(HEARTBEAT).await;
        match chat_pull_request_reviews::beat(pool, id).await {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                tracing::warn!(review = %id, %error, "could not keep a pull request's review claimed");
            }
        }
    }
}

async fn review(
    state: &AppState,
    workspace_id: Uuid,
    row: &PullRequestRow,
    claimed: &ReviewRow,
) -> Result<Judged, String> {
    let material = material(state, workspace_id, row)
        .await
        .map_err(|error| error.to_string())?;
    let moved = &material.pull.head_sha;
    if !moved.as_str().eq_ignore_ascii_case(&claimed.head) {
        return Err(format!(
            "its head moved to {} before the review began, and that head is reviewed on its own",
            short(moved.as_str())
        ));
    }
    let written = chat_pull_request_reviews::author(state.db(), row.chat_id, row.auto_fix_run_id)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(pull_request = %row.id, %error, "could not read which model wrote a pull request");
            None
        });
    let author = Author::recorded(written);
    let background = Background {
        workspace: Some(workspace_id),
        subject: Subject::Chat(row.chat_id),
        actor: row.auto_fix_by,
    };
    let venue = match Venue::for_workspace(state, workspace_id).await {
        Ok(venue) => venue,
        Err(error) => {
            if let Some(denial) = error.denial() {
                background.refused(state, denial, author.model()).await;
            }
            return Err(error.to_string());
        }
    };
    judge(state, &background, &venue, &author, &material, claimed.id).await
}

async fn material(
    state: &AppState,
    workspace_id: Uuid,
    row: &PullRequestRow,
) -> Result<Material, Error> {
    let credential = super::required(state, workspace_id, row).await?;
    let service = state.config().pull_requests()?;
    let reference = service.pull_request(&row.url)?;
    let (pull, diff, files, token) = {
        let (service, reference) = (&service, &reference);
        state
            .github()
            .retrying(state.db(), credential, |token| async move {
                let pull = service.fetch_pull(reference, &token).await?;
                let files = service
                    .fetch_files(reference, &token)
                    .await
                    .unwrap_or_default();
                let diff = reviewed(service, reference, &token, &files).await?;
                Ok::<_, Error>((pull, diff, files, token))
            })
            .await?
    };
    Ok(Material {
        service,
        reference,
        token,
        pull,
        diff,
        files,
    })
}

/// The diff of the pull request at `reference`, read as far as the reviews of
/// it can hold between them.
///
/// GitHub refuses the diff of a pull request past twenty thousand lines
/// outright, with 406 and nothing to read. It still serves the per-file
/// patches, so that refusal falls back to a diff assembled from the `files`
/// already listed rather than leaving the head with no review at all.
async fn reviewed(
    service: &PullRequestService,
    reference: &PullRequestReference,
    token: &SecretValue,
    files: &[ChangedFile],
) -> Result<String, Error> {
    match service
        .fetch_diff(reference, token, DIFF_BYTES * DIFF_PARTS)
        .await
    {
        Ok(excerpt) => Ok(excerpt.to_string()),
        Err(PullRequestError::Refused {
            status: NOT_ACCEPTABLE,
            ..
        }) => Ok(chunks::assembled(files)),
        Err(error) => Err(error.into()),
    }
}

/// One review of `material` by a model other than `author` when there is one,
/// asking the next in the lineup when one gives no verdict, and giving up with
/// the reason when none can.
async fn judge(
    state: &AppState,
    background: &Background,
    venue: &Venue,
    author: &Author,
    material: &Material,
    key: Uuid,
) -> Result<Judged, String> {
    let config = &state.config().auto;
    let outages = Outages::default();
    let assignment = Assignment {
        title: &material.pull.title,
        description: ASSIGNMENT,
        criteria: None,
    };
    let mut verdictless = 0;
    loop {
        let round = u32::try_from(verdictless + 1).unwrap_or(u32::MAX);
        let lineup = venue
            .lineup(author, &config.review_models, round)
            .map_err(|unavailable| unavailable.to_string())?;
        let lineup = match venue.admitted(lineup).await {
            Ok(lineup) => lineup,
            Err(denial) => {
                background.refused(state, denial, author.model()).await;
                return Err(denial.to_string());
            }
        };
        let names: Vec<String> = lineup
            .iter()
            .map(|reviewer| reviewer.model.clone())
            .collect();
        let index = outages.next(key, &names).unwrap_or(0);
        let reviewer = lineup
            .get(index)
            .cloned()
            .ok_or_else(|| Unavailable::NoModel.to_string())?;
        if config.require_distinct_reviewer
            && let Some(reason) = model::objection(author, &reviewer)
        {
            return Err(reason.to_string());
        }
        let outcome = review::run_chunked(
            &venue.endpoint,
            venue.backend.clone(),
            material.service.clone(),
            ReviewRequest {
                task: assignment,
                brief: None,
                brief_chars: config.brief_chars,
                pull: &material.pull,
                diff: material.diff.clone(),
                files: material.files.clone(),
                open: &[],
                prior: &[],
                round: 1,
                reviewer: reviewer.model.clone(),
                same_model: reviewer.same_model,
                token: material.token.clone(),
                reference: material.reference.clone(),
            },
            DIFF_BYTES,
            DIFF_PARTS,
        )
        .await;
        let error = match outcome {
            Ok(verdict) => {
                return Ok(Judged {
                    reviewer: reviewer.model,
                    verdict: verdict.outcome.into(),
                    summary: verdict.summary,
                    findings: verdict.findings,
                });
            }
            Err(error) => error,
        };
        let recovery = recover(
            &error,
            &reviewer.model,
            verdictless,
            &Attempt {
                outages: &outages,
                project: key,
                task: key,
                lineup: &names,
                now: Utc::now(),
                origin: venue.endpoint.origin(),
            },
        );
        match recovery.next {
            Next::Pause(reason) => return Err(reason),
            Next::Retry(reason) => {
                tracing::info!(review = %key, reason, "asking a pull request's reviewer again");
                if recovery.missed.is_some() {
                    verdictless += 1;
                } else {
                    tokio::time::sleep(UNANSWERED).await;
                }
            }
        }
    }
}

async fn announce(state: &AppState, row: &PullRequestRow, settled: &ReviewRow) {
    let metadata = serde_json::json!({
        "source": PULL_REQUEST_REVIEW,
        "pull_request_id": row.id,
        "review_id": settled.id,
        "head": settled.head,
        "link": row.url,
    });
    let content = said(
        row,
        &settled.head,
        &Review::from(settled.clone()),
        settled.retries(),
    );
    if let Some(notice) = notice::post(state.db(), row.chat_id, &content, metadata).await {
        notice.publish();
    }
}

/// What the chat is told of the `review` of `head` once it ended, and, when it
/// reached no verdict, whether it `retries`.
fn said(row: &PullRequestRow, head: &str, review: &Review, retries: bool) -> String {
    let subject = format!(
        "[{owner}/{repo}#{number}]({url}) at `{head}`",
        owner = row.owner,
        repo = row.repo,
        number = row.number,
        url = row.url,
        head = short(head),
    );
    if review.phase != Phase::Reviewed {
        let reason = review.reason.as_deref().unwrap_or("no reason was recorded");
        let next = if retries {
            format!(
                "Zone tries again in {} minutes.",
                chat_pull_request_reviews::RETRY.as_secs() / 60
            )
        } else {
            "Zone has stopped trying on that head; the next one pushed is reviewed afresh."
                .to_string()
        };
        return format!(
            "Zone could not review {subject}: {reason}. That head is not ready to merge. {next}"
        );
    }
    let reviewer = review.reviewer.as_deref().unwrap_or("a model");
    let mut said = format!(
        "Zone's independent review of {subject}, by {reviewer}, {}.",
        review.found()
    );
    if !review.clears() {
        said.push_str(" It is not ready to merge until they are addressed");
        said.push_str(if row.auto_fix && row.auto_fix_by.is_some() {
            ", and auto-fix starts a run to address them."
        } else {
            "."
        });
    }
    if let Some(summary) = review
        .summary
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        said.push_str("\n\n");
        said.push_str(summary.trim());
    }
    if !review.findings.is_empty() {
        said.push('\n');
        for finding in &review.findings {
            said.push_str("\n- ");
            said.push_str(&super::complaint::line(finding));
        }
    }
    said
}

fn short(head: &str) -> &str {
    head.get(..7).unwrap_or(head)
}

#[cfg(test)]
mod tests {
    use abnegate_secret::SecretValue;
    use abnegate_vcs::{BranchName, Mergeability, PullRequestDetail, PullRequestService};
    use chrono::Utc;
    use serde_json::Value;

    use super::*;
    use crate::config::Config;
    use crate::db::auto_projects::Finding;
    use crate::db::chat_pull_request_reviews::Verdict;
    use crate::db::chat_pull_requests::{self, NewPullRequest};
    use crate::db::chats::create_chat;
    use crate::services::chat::pull_request::{AutoMerge, Mergeable, State};
    use crate::workers::auto_project::review::testing::{
        ORGANIZATION_KEY, Organization, Saved, completing, received,
    };

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const NEXT: &str = "fedcba9876543210fedcba9876543210fedcba98";
    const APPROVAL: &str = "Read it.\n<zone-review>\n{\"verdict\":\"approve\",\"summary\":\"The cart is sound.\",\"findings\":[],\"addressed\":[]}\n</zone-review>";

    async fn pool() -> PgPool {
        PgPool::connect(&std::env::var("TEST_DATABASE_URL").expect("isolated test database"))
            .await
            .expect("the test database accepts connections")
    }

    async fn pull_request(pool: &PgPool) -> PullRequestRow {
        let chat = create_chat(pool, None, "Changes", "qwen3:8b", false, true)
            .await
            .expect("a chat");
        chat_pull_requests::record(
            pool,
            &NewPullRequest {
                chat_id: chat.id,
                owner: "acme",
                repo: "widgets",
                number: 7,
                url: "https://github.com/acme/widgets/pull/7",
                title: None,
                source_id: None,
                opened_by: None,
            },
        )
        .await
        .expect("the pull request")
    }

    fn status(checks: Checks) -> Status {
        Status {
            title: "Add a cart".to_string(),
            state: State::Open,
            draft: false,
            additions: 1,
            deletions: 0,
            changed_files: 1,
            checks,
            mergeable: Mergeable::Clean,
            auto_merge: AutoMerge::unavailable(AutoMerge::MERGEABLE),
            draft_unavailable: None,
            merge_unavailable: None,
            threads: None,
            comments: Some(0),
            review: None,
            observed_at: Utc::now(),
        }
    }

    fn graced(seconds: u64) -> AutoProjectConfig {
        AutoProjectConfig {
            bot_review_grace_secs: seconds,
            ..AutoProjectConfig::default()
        }
    }

    fn greptile(head: &str) -> IssueComment {
        IssueComment::new(
            1,
            "greptile-apps[bot]",
            format!("Confidence Score: 5/5\n\nLast reviewed commit: {head}"),
            "https://github.com/acme/widgets/pull/7#issuecomment-1",
            "2026-11-30T10:00:00Z",
        )
    }

    #[tokio::test]
    async fn a_review_starts_once_the_grace_passes_when_no_bot_reviewed() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let passing = status(Checks::Passing);

        let (waiting, claimed) = due(&pool, &graced(600), row.id, &passing, HEAD, Some(&[]))
            .await
            .expect("the review");
        assert_eq!(claimed, None, "a bot still has its grace to speak");
        assert_eq!(waiting.phase, Phase::Waiting);
        assert!(!waiting.clears());

        let (reviewing, claimed) = due(&pool, &graced(0), row.id, &passing, HEAD, Some(&[]))
            .await
            .expect("the review");
        assert_eq!(reviewing.phase, Phase::Reviewing);
        assert_eq!(claimed.map(|claimed| claimed.head).as_deref(), Some(HEAD));
    }

    #[tokio::test]
    async fn no_review_starts_when_a_bot_reviewed_the_head() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let comments = [greptile(HEAD)];

        let (review, claimed) = due(
            &pool,
            &graced(0),
            row.id,
            &status(Checks::Passing),
            HEAD,
            Some(&comments),
        )
        .await
        .expect("the review");

        assert_eq!(claimed, None);
        assert_eq!(review.phase, Phase::Bot);
        assert!(review.clears(), "the bot's review stands");
    }

    #[tokio::test]
    async fn a_bot_that_reviewed_another_head_does_not_stand_for_this_one() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let comments = [greptile(NEXT)];

        let (_, claimed) = due(
            &pool,
            &graced(0),
            row.id,
            &status(Checks::Passing),
            HEAD,
            Some(&comments),
        )
        .await
        .expect("the review");

        assert!(claimed.is_some());
    }

    #[tokio::test]
    async fn exactly_one_review_starts_however_often_and_however_many_readers_poll() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let passing = status(Checks::Passing);
        let config = graced(0);

        let polls = futures::future::join_all(
            (0..12).map(|_| due(&pool, &config, row.id, &passing, HEAD, Some(&[]))),
        )
        .await;
        let started = polls
            .into_iter()
            .map(|poll| poll.expect("the review"))
            .filter(|(_, claimed)| claimed.is_some())
            .count();
        assert_eq!(started, 1, "{started} reviews of one head started");

        for _ in 0..3 {
            let (review, claimed) = due(&pool, &config, row.id, &passing, HEAD, Some(&[]))
                .await
                .expect("the review");
            assert_eq!(claimed, None, "a repeated poll starts no second review");
            assert_eq!(review.phase, Phase::Reviewing);
        }
    }

    #[tokio::test]
    async fn a_new_head_gets_a_review_of_its_own() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let passing = status(Checks::Passing);

        let (_, first) = due(&pool, &graced(0), row.id, &passing, HEAD, Some(&[]))
            .await
            .expect("the review");
        let (_, second) = due(&pool, &graced(0), row.id, &passing, NEXT, Some(&[]))
            .await
            .expect("the review");

        let (first, second) = (
            first.expect("the first head"),
            second.expect("the new head"),
        );
        assert_ne!(first.id, second.id);
        assert_eq!(second.head, NEXT);
    }

    #[tokio::test]
    async fn nothing_starts_before_the_checks_pass_or_while_the_conversation_is_unread() {
        let pool = pool().await;
        let row = pull_request(&pool).await;

        for checks in [
            Checks::Pending,
            Checks::Failing,
            Checks::None,
            Checks::Unknown,
        ] {
            let (review, claimed) =
                due(&pool, &graced(0), row.id, &status(checks), HEAD, Some(&[]))
                    .await
                    .expect("the review");
            assert_eq!(claimed, None, "{checks:?}");
            assert_eq!(review, Review::unreviewed(), "{checks:?}");
        }

        let (review, claimed) = due(
            &pool,
            &graced(0),
            row.id,
            &status(Checks::Passing),
            HEAD,
            None,
        )
        .await
        .expect("the review");
        assert_eq!(
            claimed, None,
            "a bot may have spoken where nothing could read"
        );
        assert!(!review.clears());
    }

    #[tokio::test]
    async fn turned_off_it_neither_reviews_nor_holds_anything_back() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let mut config = crate::state::test_config();
        config.auto = AutoProjectConfig {
            chat_review: false,
            ..graced(0)
        };
        let state = AppState::new(config, pool.clone(), None);
        let head = CommitSha::parse(HEAD).expect("a head");
        let passing = status(Checks::Passing);

        let review = consider(&state, Uuid::new_v4(), &row, &passing, &head, Some(&[])).await;

        assert_eq!(review, None);
        assert_eq!(read(&state, &row, &passing, &head).await, None);
        assert_eq!(
            chat_pull_request_reviews::get(&pool, row.id, HEAD)
                .await
                .expect("the read"),
            None,
            "the switch records nothing"
        );
        let ready = Status {
            threads: Some(super::super::threads::Threads::default()),
            ..passing
        }
        .reviewed(review);
        assert!(
            ready.ready_to_merge(),
            "an unreviewed head is not held back"
        );
        assert_eq!(super::super::held::holding(&ready), None);
    }

    #[tokio::test]
    async fn a_diff_github_will_not_render_is_reviewed_from_each_files_patch() {
        use abnegate_vcs::FileStatus;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/repos/acme/widgets/pulls/7"))
            .and(header("Accept", "application/vnd.github.diff"))
            .respond_with(ResponseTemplate::new(406).set_body_json(serde_json::json!({
                "message": "Sorry, the diff exceeded the maximum number of lines (20000)"
            })))
            .mount(&server)
            .await;
        let service = PullRequestService::standing_in_for("github.com", &server.uri())
            .expect("a stand-in for GitHub");
        let reference = service
            .pull_request("https://github.com/acme/widgets/pull/7")
            .expect("a pull request URL");
        let files = vec![
            ChangedFile::new("src/cart.ts", FileStatus::Modified, 1, 0)
                .with_patch("@@ -1 +1,2 @@\n context\n+export const total = 0;"),
            ChangedFile::new("assets/logo.png", FileStatus::Added, 0, 0),
        ];

        let diff = reviewed(&service, &reference, &SecretValue::new("token"), &files)
            .await
            .expect("a diff assembled from the patches GitHub still serves");

        assert!(
            diff.contains("diff --git a/src/cart.ts b/src/cart.ts"),
            "the refused diff is rebuilt from the per-file patches: {diff}"
        );
        assert!(
            diff.contains("+export const total = 0;"),
            "the patch itself reaches the reviewer: {diff}"
        );
        assert!(
            diff.contains("GitHub sent no hunks for this file"),
            "a file GitHub sent no patch for is still named: {diff}"
        );
    }

    fn material() -> Material {
        let service = PullRequestService::new().expect("GitHub's own origin");
        let reference = service
            .pull_request("https://github.com/acme/widgets/pull/7")
            .expect("a pull request URL");
        Material {
            service,
            reference,
            token: SecretValue::new("token"),
            pull: PullRequestDetail::new(
                "",
                std::num::NonZeroU64::new(7).expect("a pull request number"),
                "Add a cart",
                BranchName::parse("zone/cart").expect("a branch"),
                CommitSha::parse(HEAD).expect("a commit"),
                BranchName::parse("main").expect("a branch"),
                "",
            )
            .with_mergeable(Mergeability::Unknown),
            diff: "diff --git a/src/cart.ts b/src/cart.ts\n+export const total = 0;".to_string(),
            files: Vec::new(),
        }
    }

    /// A workspace whose saved endpoint reviews on `fast`, on an instance that
    /// requires `distinct` reviewers, and the endpoint it saved.
    async fn venue(
        fast: &str,
        distinct: bool,
    ) -> (AppState, Venue, Organization, wiremock::MockServer) {
        let saved = completing(APPROVAL, "stop").await;
        let host = saved.uri();
        let organization = Organization::saving(Saved {
            host: Some(&host),
            key: Some(ORGANIZATION_KEY),
            fast: Some(fast),
        })
        .await;
        let instance = organization.state("http://127.0.0.1:1");
        let state = AppState::new(
            Config {
                auto: AutoProjectConfig {
                    require_distinct_reviewer: distinct,
                    ..AutoProjectConfig::default()
                },
                ..instance.config().clone()
            },
            organization.pool.clone(),
            None,
        );
        let venue = Venue::for_workspace(&state, organization.workspace)
            .await
            .expect("an endpoint needs no sign-in");
        (state, venue, organization, saved)
    }

    fn background() -> Background {
        Background {
            workspace: None,
            subject: Subject::Chat(Uuid::nil()),
            actor: None,
        }
    }

    #[tokio::test]
    async fn a_review_runs_on_the_saved_model_when_another_wrote_the_change() {
        let (state, venue, organization, saved) = venue("gemma3:27b", true).await;
        let author = Author::recorded(Some("qwen3:32b".to_string()));

        let judged = judge(
            &state,
            &background(),
            &venue,
            &author,
            &material(),
            Uuid::new_v4(),
        )
        .await;
        organization.remove().await;

        let judged = judged.expect("another model reviews it");
        assert_eq!(judged.reviewer, "gemma3:27b");
        assert_eq!(judged.verdict, Verdict::Approve);
        let requests = received(&saved).await;
        let body: Value = requests[0].body_json().expect("a completion request");
        assert_eq!(body["model"], "gemma3:27b");
    }

    #[tokio::test]
    async fn the_author_is_passed_over_though_it_is_the_first_reviewer_named() {
        let instance = completing(APPROVAL, "stop").await;
        let pool = pool().await;
        let suffix = Uuid::new_v4().simple().to_string();
        let organization =
            crate::db::organizations::create_organization(&pool, "Review", &suffix, None)
                .await
                .expect("an organization");
        let workspace = crate::db::workspaces::create_workspace(
            &pool,
            organization.id,
            "Review",
            &suffix,
            None,
        )
        .await
        .expect("a workspace");
        let state = AppState::new(
            Config {
                litellm_host: instance.uri(),
                ollama_host: "http://127.0.0.1:1".to_string(),
                auto: AutoProjectConfig {
                    review_models: vec!["qwen3:32b".to_string(), "gemma3:27b".to_string()],
                    ..AutoProjectConfig::default()
                },
                ..crate::state::test_config()
            },
            pool.clone(),
            None,
        );
        let venue = Venue::for_workspace(&state, workspace.id)
            .await
            .expect("the instance's endpoint");
        let author = Author::recorded(Some("qwen3:32b".to_string()));

        let judged = judge(
            &state,
            &background(),
            &venue,
            &author,
            &material(),
            Uuid::new_v4(),
        )
        .await
        .expect("another model reviews it");

        assert_eq!(judged.reviewer, "gemma3:27b");
        let models: Vec<Value> = received(&instance)
            .await
            .iter()
            .map(|request| request.body_json::<Value>().expect("a completion")["model"].clone())
            .collect();
        assert_eq!(
            models,
            ["gemma3:27b"],
            "the author was asked to review itself"
        );
    }

    #[test]
    fn a_summary_this_deployments_own_app_or_a_workflow_wrote_is_no_review() {
        let written = |author: &str| {
            IssueComment::new(
                1,
                author,
                format!("Confidence Score: 5/5\n\nLast reviewed commit: {HEAD}"),
                "https://github.com/acme/widgets/pull/7#issuecomment-1",
                "2026-11-30T10:00:00Z",
            )
        };
        let excluded = ["zone-acme".to_string(), WORKFLOWS.to_string()];

        assert!(!summarised(&[written("zone-acme[bot]")], HEAD, &excluded));
        assert!(!summarised(
            &[written("github-actions[bot]")],
            HEAD,
            &excluded
        ));
        assert!(summarised(
            &[written("greptile-apps[bot]")],
            HEAD,
            &excluded
        ));
    }

    #[tokio::test]
    async fn a_workflows_summary_does_not_spare_a_head_its_review() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let comment = IssueComment::new(
            1,
            "github-actions[bot]",
            format!("Confidence Score: 5/5\n\nLast reviewed commit: {HEAD}"),
            "https://github.com/acme/widgets/pull/7#issuecomment-1",
            "2026-11-30T10:00:00Z",
        );

        let (_, claimed) = due(
            &pool,
            &graced(0),
            row.id,
            &status(Checks::Passing),
            HEAD,
            Some(&[comment]),
        )
        .await
        .expect("the review");

        assert!(claimed.is_some());
    }

    #[test]
    fn the_chat_is_told_whether_a_review_that_failed_is_tried_again() {
        let failed = Review {
            phase: Phase::Failed,
            reason: Some("the endpoint was restarting".to_string()),
            ..Review::unreviewed()
        };

        let again = said(&row(), HEAD, &failed, true);
        let stopped = said(&row(), HEAD, &failed, false);

        assert!(again.contains("the endpoint was restarting"), "{again}");
        assert!(again.contains("tries again in 15 minutes"), "{again}");
        assert!(stopped.contains("stopped trying on that head"), "{stopped}");
    }

    #[tokio::test]
    async fn the_author_never_reviews_itself_when_a_distinct_reviewer_is_required() {
        let (state, venue, organization, saved) = venue("qwen3:32b", true).await;
        let author = Author::recorded(Some("qwen3:32b".to_string()));

        let judged = judge(
            &state,
            &background(),
            &venue,
            &author,
            &material(),
            Uuid::new_v4(),
        )
        .await;
        organization.remove().await;

        let reason = judged.expect_err("only the author could review it");
        assert!(
            reason.contains("no model other than the one that wrote the change"),
            "{reason}"
        );
        assert!(
            received(&saved).await.is_empty(),
            "the author was asked to review itself"
        );
    }

    fn settled(findings: Vec<Finding>) -> Review {
        let verdict = if findings.is_empty() {
            Verdict::Approve
        } else {
            Verdict::RequestChanges
        };
        Review {
            phase: Phase::Reviewed,
            reviewer: Some("gemma3:27b".to_string()),
            verdict: Some(verdict),
            summary: Some("The total ignores tax.".to_string()),
            findings,
            reason: None,
            reviewed_at: Some(Utc::now()),
        }
    }

    fn row() -> PullRequestRow {
        PullRequestRow {
            id: Uuid::new_v4(),
            chat_id: Uuid::new_v4(),
            provider: chat_pull_requests::GITHUB.to_string(),
            owner: "acme".to_string(),
            repo: "widgets".to_string(),
            number: 7,
            url: "https://github.com/acme/widgets/pull/7".to_string(),
            title: None,
            source_id: None,
            dismissed_at: None,
            created_at: Utc::now(),
            auto_fix: true,
            auto_fix_run_id: None,
            auto_fix_by: Some(Uuid::new_v4()),
            auto_fix_head: None,
            auto_merge: false,
            auto_fixing: false,
            offline: false,
        }
    }

    #[test]
    fn the_chat_is_told_what_the_review_found_and_that_the_head_is_held_back() {
        let finding = Finding {
            id: "r1-1".to_string(),
            severity: "major".to_string(),
            file: Some("src/cart.ts".to_string()),
            line: Some(3),
            title: "Tax is ignored".to_string(),
            detail: "Add it to the total.".to_string(),
            thread_id: None,
            reviewer: None,
        };

        let told = said(&row(), HEAD, &settled(vec![finding]), false);

        assert!(
            told.contains("[acme/widgets#7](https://github.com/acme/widgets/pull/7) at `0123456`"),
            "{told}"
        );
        assert!(told.contains("by gemma3:27b, found 1 finding."), "{told}");
        assert!(told.contains("not ready to merge"), "{told}");
        assert!(told.contains("auto-fix starts a run"), "{told}");
        assert!(told.contains("src/cart.ts:3"), "{told}");
        assert!(told.contains("Tax is ignored"), "{told}");
    }

    #[test]
    fn the_chat_is_told_when_the_review_found_nothing() {
        let told = said(&row(), HEAD, &settled(Vec::new()), false);

        assert!(told.contains("found nothing to change."), "{told}");
        assert!(!told.contains("not ready to merge"), "{told}");
    }
}
