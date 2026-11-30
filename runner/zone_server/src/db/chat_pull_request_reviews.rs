//! Zone's independent review of each head of a chat's pull request.
//!
//! One row per head, created the first time a status read finds that head's
//! checks passing. The row is the claim: it moves from waiting to reviewing in
//! one conditional update, so however many polls and replicas read the same
//! head at once, exactly one of them starts its review.

mod judged;
mod phase;
mod verdict;

use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::types::Json;
use sqlx::{Executor, PgPool, Postgres};
use uuid::Uuid;

use super::DbResult;
use super::auto_projects::Finding;

pub use judged::Judged;
pub use phase::Phase;
pub use verdict::Verdict;

/// How long a review may go without its heartbeat before another reader takes
/// it over, since the process running it is gone.
pub const ABANDONED: Duration = Duration::from_secs(120);

/// How long a review that reached no verdict waits before it is tried again:
/// most such failures are an endpoint restarting or GitHub answering 5xx.
pub const RETRY: Duration = Duration::from_secs(15 * 60);

/// How many times one head's review runs before a failure is left standing,
/// since each run spends a model's tokens on the same diff.
pub const ATTEMPTS: i32 = 3;

macro_rules! columns {
    () => {
        "id, pull_request_id, head, phase, checks_passed_at, attempts, started_at, reviewer, verdict, summary, findings, reason, reviewed_at"
    };
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ReviewRow {
    pub id: Uuid,
    pub pull_request_id: Uuid,
    pub head: String,
    phase: String,
    /// When a status read first found this head's checks passing, which is
    /// what a review bot's grace is counted from.
    pub checks_passed_at: DateTime<Utc>,
    /// How many times a review of this head was started.
    pub attempts: i32,
    pub started_at: Option<DateTime<Utc>>,
    pub reviewer: Option<String>,
    verdict: Option<String>,
    pub summary: Option<String>,
    pub findings: Json<Vec<Finding>>,
    /// Why a failed review reached no verdict.
    pub reason: Option<String>,
    pub reviewed_at: Option<DateTime<Utc>>,
}

impl ReviewRow {
    pub fn phase(&self) -> Phase {
        Phase::parse(&self.phase).unwrap_or(Phase::Failed)
    }

    pub fn verdict(&self) -> Option<Verdict> {
        self.verdict.as_deref().and_then(Verdict::parse)
    }

    /// Whether a review of this head that reached no verdict runs again.
    pub fn retries(&self) -> bool {
        self.phase() == Phase::Failed && self.attempts < ATTEMPTS
    }
}

/// The review of `head`, creating it as waiting when this is the first status
/// read to find that head's checks passing, or as left to the bot when `bot`
/// says a review bot already summarised it. A bot that speaks while the head
/// is still waiting takes it over; one that speaks after Zone's review started
/// changes nothing, since that review stands too.
pub async fn sight(
    pool: &PgPool,
    pull_request_id: Uuid,
    head: &str,
    bot: bool,
) -> DbResult<ReviewRow> {
    let sighted: Option<ReviewRow> = sqlx::query_as(concat!(
        "INSERT INTO chat_pull_request_reviews (pull_request_id, head, phase)
         VALUES ($1, $2, CASE WHEN $3 THEN 'bot' ELSE 'waiting' END)
         ON CONFLICT (pull_request_id, head) DO UPDATE SET phase = 'bot'
             WHERE $3 AND chat_pull_request_reviews.phase = 'waiting'
         RETURNING ",
        columns!()
    ))
    .bind(pull_request_id)
    .bind(head)
    .bind(bot)
    .fetch_optional(pool)
    .await?;
    match sighted {
        Some(sighted) => Ok(sighted),
        None => get(pool, pull_request_id, head)
            .await?
            .ok_or(sqlx::Error::RowNotFound),
    }
}

/// The review of `head`, if any status read ever found its checks passing.
pub async fn get<'e, E>(
    executor: E,
    pull_request_id: Uuid,
    head: &str,
) -> DbResult<Option<ReviewRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM chat_pull_request_reviews WHERE pull_request_id = $1 AND head = $2"
    ))
    .bind(pull_request_id)
    .bind(head)
    .fetch_optional(executor)
    .await
}

/// Claims the review of `head` for this reader, answering with it only when
/// this call is the one that started it: the head has waited out the bot's
/// `grace` since its checks passed, the review that held it stopped beating
/// for [`ABANDONED`], or one that reached no verdict has waited [`RETRY`] and
/// has attempts left. The pull request must still be shown in its chat.
pub async fn claim<'e, E>(
    executor: E,
    pull_request_id: Uuid,
    head: &str,
    grace: Duration,
) -> DbResult<Option<ReviewRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as(concat!(
        "UPDATE chat_pull_request_reviews
         SET phase = 'reviewing', started_at = NOW(), heartbeat_at = NOW(), attempts = attempts + 1
         WHERE pull_request_id = $1 AND head = $2
           AND (
               (phase = 'waiting' AND checks_passed_at <= NOW() - make_interval(secs => $3))
               OR (phase = 'reviewing' AND heartbeat_at < NOW() - make_interval(secs => $4))
               OR (phase = 'failed' AND attempts < $5
                   AND reviewed_at <= NOW() - make_interval(secs => $6))
           )
           AND EXISTS (
               SELECT 1 FROM chat_pull_requests
               WHERE chat_pull_requests.id = $1 AND chat_pull_requests.dismissed_at IS NULL
           )
         RETURNING ",
        columns!()
    ))
    .bind(pull_request_id)
    .bind(head)
    .bind(grace.as_secs_f64())
    .bind(ABANDONED.as_secs_f64())
    .bind(ATTEMPTS)
    .bind(RETRY.as_secs_f64())
    .fetch_optional(executor)
    .await
}

/// Says the review `id` is still running, so nobody takes it over.
pub async fn beat<'e, E>(executor: E, id: Uuid) -> DbResult<bool>
where
    E: Executor<'e, Database = Postgres>,
{
    Ok(sqlx::query(
        "UPDATE chat_pull_request_reviews SET heartbeat_at = NOW() WHERE id = $1 AND phase = 'reviewing'",
    )
    .bind(id)
    .execute(executor)
    .await?
    .rows_affected()
        == 1)
}

/// Records the verdict the review `id` reached, unless another reader already
/// settled it.
pub async fn finish<'e, E>(executor: E, id: Uuid, judged: &Judged) -> DbResult<Option<ReviewRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as(concat!(
        "UPDATE chat_pull_request_reviews
         SET phase = 'reviewed', reviewer = $2, verdict = $3, summary = $4, findings = $5,
             reason = NULL, reviewed_at = NOW()
         WHERE id = $1 AND phase = 'reviewing'
         RETURNING ",
        columns!()
    ))
    .bind(id)
    .bind(&judged.reviewer)
    .bind(judged.verdict.as_str())
    .bind(&judged.summary)
    .bind(Json(&judged.findings))
    .fetch_optional(executor)
    .await
}

/// Records why the review `id` reached no verdict, unless another reader
/// already settled it.
pub async fn fail<'e, E>(executor: E, id: Uuid, reason: &str) -> DbResult<Option<ReviewRow>>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as(concat!(
        "UPDATE chat_pull_request_reviews
         SET phase = 'failed', reason = $2, reviewed_at = NOW()
         WHERE id = $1 AND phase = 'reviewing'
         RETURNING ",
        columns!()
    ))
    .bind(id)
    .bind(reason)
    .fetch_optional(executor)
    .await
}

/// How many heads of the pull request a review reached a verdict on.
pub async fn reviewed<'e, E>(executor: E, pull_request_id: Uuid) -> DbResult<i64>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM chat_pull_request_reviews WHERE pull_request_id = $1 AND phase = 'reviewed'",
    )
    .bind(pull_request_id)
    .fetch_one(executor)
    .await
}

/// The model that last wrote to the pull request: the chat's latest turn, or
/// the auto-fix `run` when that settled after it, falling back to the model
/// the chat is set to when neither recorded one.
pub async fn author<'e, E>(
    executor: E,
    chat_id: Uuid,
    run: Option<Uuid>,
) -> DbResult<Option<String>>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_scalar(
        "SELECT COALESCE(
             (SELECT written.model FROM (
                  SELECT model, recorded_at AS at FROM chat_token_usage WHERE chat_id = $1
                  UNION ALL
                  SELECT model, completed_at::timestamptz FROM task_runs
                  WHERE id = $2 AND completed_at IS NOT NULL AND model IS NOT NULL
              ) AS written
              ORDER BY written.at DESC
              LIMIT 1),
             (SELECT model_name FROM chats WHERE id = $1)
         )",
    )
    .bind(chat_id)
    .bind(run)
    .fetch_one(executor)
    .await
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::db::chat_pull_requests::{self, NewPullRequest};
    use crate::db::chats::create_chat;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const NEXT: &str = "fedcba9876543210fedcba9876543210fedcba98";

    async fn pool() -> PgPool {
        PgPool::connect(&std::env::var("TEST_DATABASE_URL").expect("isolated test database"))
            .await
            .expect("the test database accepts connections")
    }

    async fn pull_request(pool: &PgPool) -> chat_pull_requests::PullRequestRow {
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

    #[tokio::test]
    async fn a_head_is_claimed_only_once_its_grace_has_passed() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let sighted = sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        assert_eq!(sighted.phase(), Phase::Waiting);

        let early = claim(&pool, row.id, HEAD, Duration::from_secs(600))
            .await
            .expect("the claim");
        assert_eq!(early, None, "a bot still has its grace to speak");

        let claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the grace has passed");
        assert_eq!(claimed.phase(), Phase::Reviewing);
        assert!(claimed.started_at.is_some());
    }

    #[tokio::test]
    async fn sighting_a_head_again_keeps_the_clock_it_started() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        let first = sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let again = sight(&pool, row.id, HEAD, false).await.expect("a sighting");

        assert_eq!(first, again);
    }

    #[tokio::test]
    async fn a_head_is_claimed_exactly_once_however_many_readers_race_for_it() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");

        let claims =
            futures::future::join_all((0..16).map(|_| claim(&pool, row.id, HEAD, Duration::ZERO)))
                .await;

        let won = claims
            .into_iter()
            .map(|claim| claim.expect("the claim"))
            .filter(Option::is_some)
            .count();
        assert_eq!(
            won, 1,
            "concurrent readers started {won} reviews of one head"
        );
        let again = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim");
        assert_eq!(again, None, "a later poll starts no second review");
    }

    #[tokio::test]
    async fn a_new_head_gets_a_review_of_its_own() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let first = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the first head");

        sight(&pool, row.id, NEXT, false).await.expect("a sighting");
        let second = claim(&pool, row.id, NEXT, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the new head is reviewed too");

        assert_ne!(first.id, second.id);
        assert_eq!(second.head, NEXT);
    }

    #[tokio::test]
    async fn a_head_a_bot_reviewed_is_never_claimed() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let taken = sight(&pool, row.id, HEAD, true).await.expect("the bot");
        assert_eq!(
            taken.phase(),
            Phase::Bot,
            "a bot that speaks in its grace takes the head"
        );

        let claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim");
        assert_eq!(claimed, None);
    }

    #[tokio::test]
    async fn a_bot_that_speaks_after_zones_review_started_changes_nothing() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the review");

        let late = sight(&pool, row.id, HEAD, true).await.expect("the bot");

        assert_eq!(late.phase(), Phase::Reviewing);
    }

    #[tokio::test]
    async fn a_dismissed_pull_request_starts_no_review() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        chat_pull_requests::dismiss(&pool, row.chat_id, row.id, true)
            .await
            .expect("the dismissal");

        let claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim");

        assert_eq!(claimed, None);
    }

    #[tokio::test]
    async fn a_settled_review_is_settled_once() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the review");
        let judged = Judged {
            reviewer: "gemma3:27b".to_string(),
            verdict: Verdict::RequestChanges,
            summary: "The total ignores tax.".to_string(),
            findings: vec![Finding {
                id: "r1-1".to_string(),
                severity: "major".to_string(),
                file: Some("src/cart.ts".to_string()),
                line: Some(3),
                title: "Tax is ignored".to_string(),
                detail: "Add it.".to_string(),
                thread_id: None,
                reviewer: None,
            }],
        };

        let finished = finish(&pool, claimed.id, &judged)
            .await
            .expect("the update")
            .expect("the review was running");
        assert_eq!(finished.phase(), Phase::Reviewed);
        assert_eq!(finished.verdict(), Some(Verdict::RequestChanges));
        assert_eq!(finished.reviewer.as_deref(), Some("gemma3:27b"));
        assert_eq!(finished.findings.0, judged.findings);
        assert!(finished.reviewed_at.is_some());
        assert_eq!(reviewed(&pool, row.id).await.expect("the count"), 1);

        assert_eq!(
            fail(&pool, claimed.id, "too late")
                .await
                .expect("the update"),
            None,
            "a settled review is not settled again"
        );
        assert!(!beat(&pool, claimed.id).await.expect("the beat"));
    }

    #[tokio::test]
    async fn a_review_whose_runner_stopped_beating_is_taken_over() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the review");
        assert_eq!(
            claim(&pool, row.id, HEAD, Duration::ZERO)
                .await
                .expect("the claim"),
            None,
            "a beating review is left to its runner"
        );

        sqlx::query(
            "UPDATE chat_pull_request_reviews SET heartbeat_at = NOW() - INTERVAL '1 hour' WHERE id = $1",
        )
        .bind(claimed.id)
        .execute(&pool)
        .await
        .expect("the runner goes quiet");

        let taken = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim");
        assert_eq!(taken.map(|taken| taken.id), Some(claimed.id));
    }

    #[tokio::test]
    async fn a_review_that_reached_no_verdict_runs_again_after_a_wait_until_its_attempts_run_out() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let mut claimed = claim(&pool, row.id, HEAD, Duration::ZERO)
            .await
            .expect("the claim")
            .expect("the review");
        for attempt in 1..=ATTEMPTS {
            assert_eq!(claimed.attempts, attempt);
            let failed = fail(&pool, claimed.id, "the endpoint was restarting")
                .await
                .expect("the update")
                .expect("the review was running");
            assert_eq!(failed.retries(), attempt < ATTEMPTS);
            assert_eq!(
                claim(&pool, row.id, HEAD, Duration::ZERO)
                    .await
                    .expect("the claim"),
                None,
                "a failure waits before it is tried again"
            );
            sqlx::query(
                "UPDATE chat_pull_request_reviews SET reviewed_at = NOW() - INTERVAL '1 hour' WHERE id = $1",
            )
            .bind(claimed.id)
            .execute(&pool)
            .await
            .expect("the wait passes");
            match claim(&pool, row.id, HEAD, Duration::ZERO)
                .await
                .expect("the claim")
            {
                Some(again) => claimed = again,
                None => {
                    assert_eq!(attempt, ATTEMPTS, "attempt {attempt} was not retried");
                    return;
                }
            }
        }
        panic!("a head was reviewed more than {ATTEMPTS} times");
    }

    #[tokio::test]
    async fn a_waiting_head_is_sighted_without_being_written_again() {
        let pool = pool().await;
        let row = pull_request(&pool).await;
        sight(&pool, row.id, HEAD, false).await.expect("a sighting");
        let written = |pool: PgPool| async move {
            sqlx::query_scalar::<_, String>(
                "SELECT xmin::text FROM chat_pull_request_reviews WHERE pull_request_id = $1",
            )
            .bind(row.id)
            .fetch_one(&pool)
            .await
            .expect("the row's version")
        };
        let before = written(pool.clone()).await;

        sight(&pool, row.id, HEAD, false).await.expect("a sighting");

        assert_eq!(written(pool.clone()).await, before);
    }

    #[tokio::test]
    async fn the_author_is_whichever_wrote_to_the_pull_request_last() {
        let pool = pool().await;
        let chat = create_chat(&pool, None, "Changes", "qwen3:8b", false, true)
            .await
            .expect("a chat");
        assert_eq!(
            author(&pool, chat.id, None)
                .await
                .expect("the author")
                .as_deref(),
            Some("qwen3:8b"),
            "a chat with no recorded turn is read as the model it is set to"
        );

        let workspace: Uuid = sqlx::query_scalar(
            "WITH organization AS (
                 INSERT INTO organizations (name, slug) VALUES ('Author', gen_random_uuid()::text) RETURNING id
             )
             INSERT INTO workspaces (organization_id, name, slug)
             SELECT id, 'Author', gen_random_uuid()::text FROM organization RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .expect("a workspace");
        sqlx::query(
            "INSERT INTO chat_token_usage (chat_id, workspace_id, model, reasoning_effort, rounds, tool_calls, turn_id)
             VALUES ($1, $2, 'gemma3:27b', 'auto', 1, 0, gen_random_uuid())",
        )
        .bind(chat.id)
        .bind(workspace)
        .execute(&pool)
        .await
        .expect("a turn");

        assert_eq!(
            author(&pool, chat.id, None)
                .await
                .expect("the author")
                .as_deref(),
            Some("gemma3:27b")
        );
    }
}
