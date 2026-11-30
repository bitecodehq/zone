use std::time::{Duration, Instant};

use dashmap::DashMap;
use uuid::Uuid;

use super::state::State;
use super::status::Status;

/// How long a pull request's status is shown before GitHub is asked again. A
/// panel left open refreshes no faster than this however often it asks.
const FRESHNESS: Duration = Duration::from_secs(30);

/// How long a merged pull request's status is shown before GitHub is asked
/// again, however narrow a window the caller asked for. A merge cannot be
/// undone, so its status barely moves; a closed pull request can be reopened,
/// so it keeps the window an open one has.
const MERGED_FRESHNESS: Duration = Duration::from_secs(60 * 60);

/// What GitHub last said of each recorded pull request, by its row.
#[derive(Debug, Default)]
pub struct StatusCache {
    entries: DashMap<Uuid, (Instant, Status)>,
}

impl StatusCache {
    pub fn get(&self, id: Uuid) -> Option<Status> {
        self.within(id, FRESHNESS)
    }

    /// What GitHub last said of the pull request, if that reading is younger
    /// than `age`. The chat list asks with a wider window than the panel: a
    /// list of indicators is not worth a GitHub read per row per minute.
    pub fn within(&self, id: Uuid, age: Duration) -> Option<Status> {
        self.within_at(id, age, Instant::now())
    }

    fn within_at(&self, id: Uuid, age: Duration, now: Instant) -> Option<Status> {
        let entry = self.entries.get(&id)?;
        let (observed, status) = entry.value();
        let age = match status.state {
            State::Merged => age.max(MERGED_FRESHNESS),
            State::Open | State::Closed => age,
        };
        now.checked_duration_since(*observed)
            .is_some_and(|elapsed| elapsed < age)
            .then(|| status.clone())
    }

    pub fn put(&self, id: Uuid, status: Status) {
        self.entries.insert(id, (Instant::now(), status));
    }

    pub fn forget(&self, id: Uuid) {
        self.entries.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::super::auto_merge::AutoMerge;
    use super::super::checks::Checks;
    use super::super::mergeable::Mergeable;
    use super::super::threads::Threads;
    use super::*;

    fn status() -> Status {
        Status {
            title: "Add widgets".to_string(),
            state: State::Open,
            draft: false,
            additions: 1,
            deletions: 0,
            changed_files: 1,
            checks: Checks::Passing,
            mergeable: Mergeable::Clean,
            auto_merge: AutoMerge::unavailable(AutoMerge::UNREAD),
            draft_unavailable: None,
            merge_unavailable: None,
            threads: Some(Threads::default()),
            comments: Some(0),
            review: None,
            observed_at: Utc::now(),
        }
    }

    #[test]
    fn a_reading_older_than_the_window_asked_for_is_not_served() {
        let cache = StatusCache::default();
        let id = Uuid::new_v4();
        cache.put(id, status());
        let later = Instant::now()
            .checked_add(Duration::from_secs(60))
            .expect("a representable instant");

        assert_eq!(
            cache
                .within_at(id, Duration::from_secs(300), later)
                .map(|served| served.title),
            Some(status().title),
            "a minute-old reading was withheld from a five-minute window"
        );
        assert_eq!(
            cache.within_at(id, FRESHNESS, later),
            None,
            "a minute-old reading was served as fresh to the panel"
        );
    }

    #[test]
    fn a_merged_status_is_served_long_after_an_open_one_would_have_gone_stale() {
        let cache = StatusCache::default();
        let id = Uuid::new_v4();
        cache.put(
            id,
            Status {
                state: State::Merged,
                ..status()
            },
        );
        let later = Instant::now()
            .checked_add(Duration::from_secs(60))
            .expect("a representable instant");

        assert_eq!(
            cache
                .within_at(id, FRESHNESS, later)
                .map(|served| served.title),
            Some(status().title),
            "a minute-old merged status was read from GitHub again"
        );
    }

    #[test]
    fn a_closed_status_goes_stale_as_an_open_one_does_because_it_can_be_reopened() {
        let cache = StatusCache::default();
        let id = Uuid::new_v4();
        cache.put(
            id,
            Status {
                state: State::Closed,
                ..status()
            },
        );
        let later = Instant::now()
            .checked_add(Duration::from_secs(60))
            .expect("a representable instant");

        assert_eq!(
            cache.within_at(id, FRESHNESS, later),
            None,
            "a minute-old closed status was served as fresh, hiding a reopen"
        );
    }

    #[test]
    fn forgetting_a_merged_pull_request_leaves_nothing_to_serve() {
        let cache = StatusCache::default();
        let id = Uuid::new_v4();
        cache.put(
            id,
            Status {
                state: State::Merged,
                ..status()
            },
        );
        cache.forget(id);

        assert_eq!(cache.get(id), None);
    }

    #[test]
    fn forgetting_a_pull_request_leaves_nothing_to_serve() {
        let cache = StatusCache::default();
        let id = Uuid::new_v4();
        cache.put(id, status());
        cache.forget(id);

        assert_eq!(cache.get(id), None);
    }
}
