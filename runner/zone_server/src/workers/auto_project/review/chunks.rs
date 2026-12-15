//! The diff a review reads when one review cannot hold it.
//!
//! GitHub renders a pull request's whole diff only up to twenty thousand
//! lines, and refuses the diff media type outright past that, so a large head
//! would otherwise reach no reviewer at all. Two things stand in: a diff
//! [`assembled`] from the per-file patches GitHub still serves, and that diff
//! [`split`] into pieces a reviewer reads one at a time. The verdicts of those
//! pieces [`merge`] into the one verdict the head is judged by.

use abnegate_vcs::{ChangedFile, FileStatus};

use crate::db::auto_projects::Finding;

use super::verdict::{MAX_FINDINGS, Outcome, Verdict};

/// What GitHub answers a request for a diff it will not render with, having
/// said the diff exceeded its maximum number of lines.
pub const NOT_ACCEPTABLE: u16 = 406;

/// What a diff begins each file with.
const FILE_START: &str = "diff --git ";
/// What a diff begins each hunk with.
const HUNK_START: &str = "@@";
/// What git calls the side of a diff that has no file.
const ABSENT: &str = "/dev/null";

/// How a piece of a split diff says which piece it is. A reviewer is shown one
/// piece and judges that piece, so it has to know the rest exists.
fn heading(piece: usize, of: usize) -> String {
    format!(
        "# Part {piece} of {of} of this pull request's diff. Judge what this part shows; the other \
         parts show the rest, so nothing they change is missing.\n"
    )
}

/// What stands in for a file's hunks when GitHub sent none.
fn unpatched(file: &ChangedFile) -> String {
    format!(
        "# GitHub sent no hunks for this file: it is binary, or its diff is too large to show. It \
         is {} with {} lines added and {} removed.\n",
        file.status, file.additions, file.deletions
    )
}

/// A unified diff built from the per-file `patches` GitHub serves when it will
/// not render the whole diff.
///
/// The patches are GitHub's own hunks; the `diff --git` and `---`/`+++` header
/// lines around them are written here, so the result reads as the diff it
/// stands in for. A file GitHub sent no hunks for keeps its header and says so
/// in place of them, so a reviewer knows the file changed and that it cannot
/// see how.
///
/// Empty when `patches` is empty.
pub fn assembled(patches: &[ChangedFile]) -> String {
    let mut diff = String::new();
    for file in patches {
        let new = file.filename.as_str();
        let old = file.previous_filename.as_deref().unwrap_or(new);
        let (left, right) = match file.status {
            FileStatus::Added => (ABSENT.to_string(), format!("b/{new}")),
            FileStatus::Removed => (format!("a/{old}"), ABSENT.to_string()),
            _ => (format!("a/{old}"), format!("b/{new}")),
        };
        diff.push_str(&format!("{FILE_START}a/{old} b/{new}\n"));
        diff.push_str(&format!("--- {left}\n+++ {right}\n"));
        match file.patch.as_deref() {
            Some(patch) => {
                diff.push_str(patch.trim_end_matches('\n'));
                diff.push('\n');
            }
            None => diff.push_str(&unpatched(file)),
        }
    }
    diff
}

/// `diff` in pieces, each no longer than `budget` bytes once its heading is
/// counted, and each a diff in its own right.
///
/// A diff that already fits is one piece, unchanged and unheaded, so an
/// ordinary review reads exactly what it read before. A larger one is cut
/// between files where it can be, between hunks when one file is itself over
/// the budget, and between lines when one hunk is. It is never cut inside a
/// line, so it is never cut inside a character, and no line of the diff is
/// dropped: every piece together holds all of it.
///
/// An empty diff is one empty piece, so a review of a pull request that
/// changes nothing still runs.
pub fn split(diff: &str, budget: usize) -> Vec<String> {
    if diff.len() <= budget {
        return vec![diff.to_string()];
    }
    let pieces = packed(diff, budget);
    let of = pieces.len();
    pieces
        .into_iter()
        .enumerate()
        .map(|(index, piece)| heading(index + 1, of) + &piece)
        .collect()
}

/// `diff` cut into pieces that each fit `budget` once a heading is added.
///
/// How many pieces there are is only known once they are cut, so the room a
/// heading takes is reserved at its widest: the piece numbers cost a few bytes
/// of a budget in the tens of thousands. A budget too small to hold a heading
/// leaves a byte for the diff, and the pieces are over it rather than endless.
fn packed(diff: &str, budget: usize) -> Vec<String> {
    let room = budget
        .saturating_sub(heading(usize::MAX, usize::MAX).len())
        .max(1);
    let mut pieces: Vec<String> = Vec::new();
    let mut piece = String::new();
    for section in sections(diff) {
        for part in divided(section, room) {
            if !piece.is_empty() && piece.len() + part.len() > room {
                pieces.push(std::mem::take(&mut piece));
            }
            piece.push_str(part);
        }
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    pieces
}

/// The file sections of `diff`: each begins at a `diff --git` line and runs to
/// the next one. Anything before the first is a section of its own, so a diff
/// that does not start with a file header still travels whole.
fn sections(diff: &str) -> Vec<&str> {
    starts(diff, FILE_START)
        .windows(2)
        .map(|pair| &diff[pair[0]..pair[1]])
        .collect()
}

/// `section` in parts that each fit `room`, cut between hunks and then between
/// lines when a part is still too large. A section that fits is one part.
fn divided(section: &str, room: usize) -> Vec<&str> {
    if section.len() <= room {
        return vec![section];
    }
    starts(section, HUNK_START)
        .windows(2)
        .flat_map(|pair| lined(&section[pair[0]..pair[1]], room))
        .collect()
}

/// `text` in parts that each fit `room`, cut only between lines. A line longer
/// than `room` is a part of its own and over it: a diff line is never cut.
fn lined(text: &str, room: usize) -> Vec<&str> {
    if text.len() <= room {
        return vec![text];
    }
    let mut parts = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        if end > start && end - start + line.len() > room {
            parts.push(&text[start..end]);
            start = end;
        }
        end += line.len();
    }
    if end > start {
        parts.push(&text[start..end]);
    }
    parts
}

/// Where each record beginning with `marker` at the start of a line starts in
/// `text`, with the start of the text and its end, so a window over the result
/// is a record.
fn starts(text: &str, marker: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if offset > 0 && line.starts_with(marker) {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts.push(text.len());
    starts
}

/// The one verdict `pieces` of a split diff reach together, by `reviewer`.
///
/// A piece that asks for changes decides the whole: the head is judged on
/// every part of itself, so one part needing work is enough. Findings keep
/// their round and are numbered afresh across the pieces, so no two share an
/// id, and are cut off at [`MAX_FINDINGS`] with a line saying so rather than
/// failing a review that found more. Each piece's summary is kept under the
/// part it came from.
///
/// `None` when `pieces` is empty, which only an empty lineup reaches.
pub fn merge(pieces: Vec<Verdict>, round: i32) -> Option<Verdict> {
    let of = pieces.len();
    if of == 0 {
        return None;
    }
    let outcome = if pieces
        .iter()
        .any(|piece| piece.outcome == Outcome::RequestChanges)
    {
        Outcome::RequestChanges
    } else {
        Outcome::Approve
    };
    let mut summary = String::new();
    let mut findings: Vec<Finding> = Vec::new();
    let mut addressed = Vec::new();
    let mut raised = 0;
    for (index, piece) in pieces.into_iter().enumerate() {
        if !piece.summary.is_empty() {
            if !summary.is_empty() {
                summary.push_str("\n\n");
            }
            summary.push_str(&format!("Part {} of {of}: {}", index + 1, piece.summary));
        }
        raised += piece.findings.len();
        for finding in piece.findings {
            if findings.len() == MAX_FINDINGS {
                continue;
            }
            findings.push(Finding {
                id: format!("r{round}-{}", findings.len() + 1),
                ..finding
            });
        }
        addressed.extend(piece.addressed);
    }
    if raised > findings.len() {
        if !summary.is_empty() {
            summary.push_str("\n\n");
        }
        summary.push_str(&format!(
            "The parts raised {raised} findings together, more than the {MAX_FINDINGS} one review \
             carries; the first {} are kept.",
            findings.len()
        ));
    }
    addressed.sort();
    addressed.dedup();
    Some(Verdict {
        outcome,
        summary,
        findings,
        addressed,
    })
}

/// `summary`, saying that only `read` of the diff's `of` parts were judged.
///
/// A verdict that did not see all of a diff says so where it is read, rather
/// than reading as a judgement of the whole change.
pub fn unread(summary: &str, read: usize, of: usize) -> String {
    let note = format!(
        "This pull request's diff is larger than {read} of the {of} parts a review reads, so \
         parts {} to {of} were not judged. What they change is not covered by this verdict.",
        read + 1
    );
    if summary.is_empty() {
        return note;
    }
    format!("{summary}\n\n{note}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A diff of `files` files, each with `lines` added lines, so its size is
    /// known without counting it.
    fn diff(files: usize, lines: usize) -> String {
        (1..=files)
            .map(|file| {
                let body: String = (1..=lines).map(|line| format!("+line {line}\n")).collect();
                format!(
                    "diff --git a/src/file{file}.rs b/src/file{file}.rs\n--- \
                     a/src/file{file}.rs\n+++ b/src/file{file}.rs\n@@ -0,0 +1,{lines} @@\n{body}"
                )
            })
            .collect()
    }

    fn finding(id: &str, severity: &str) -> Finding {
        Finding {
            id: id.to_string(),
            severity: severity.to_string(),
            file: None,
            line: None,
            title: format!("finding {id}"),
            detail: String::new(),
            thread_id: None,
            reviewer: None,
        }
    }

    fn verdict(outcome: Outcome, summary: &str, findings: Vec<Finding>) -> Verdict {
        Verdict {
            outcome,
            summary: summary.to_string(),
            findings,
            addressed: Vec::new(),
        }
    }

    #[test]
    fn a_diff_within_the_budget_is_one_unchanged_piece() {
        let whole = diff(3, 4);

        let pieces = split(&whole, whole.len());

        assert_eq!(pieces, vec![whole.clone()]);
        assert!(
            !pieces[0].contains("# Part"),
            "a review that reads the whole diff is told nothing about parts"
        );
    }

    #[test]
    fn an_empty_diff_is_one_empty_piece() {
        assert_eq!(split("", 100), vec![String::new()]);
    }

    #[test]
    fn a_split_diff_keeps_every_line_and_fits_its_budget() {
        let whole = diff(8, 20);
        let budget = whole.len() / 4;

        let pieces = split(&whole, budget);

        assert!(
            pieces.len() > 1,
            "a diff over its budget is more than one piece"
        );
        for (index, piece) in pieces.iter().enumerate() {
            assert!(
                piece.len() <= budget,
                "part {} is {} bytes, over the {budget} budget",
                index + 1,
                piece.len()
            );
            assert!(
                piece.starts_with(&format!("# Part {} of {}", index + 1, pieces.len())),
                "part {} says which part it is",
                index + 1
            );
        }
        let rejoined: String = pieces
            .iter()
            .map(|piece| {
                piece
                    .split_once('\n')
                    .expect("a heading and a body")
                    .1
                    .to_string()
            })
            .collect();
        assert_eq!(rejoined, whole, "the parts together hold the whole diff");
    }

    #[test]
    fn a_split_diff_is_cut_between_files_when_it_can_be() {
        let whole = diff(4, 60);

        let pieces = split(&whole, whole.len() / 2);

        for piece in &pieces {
            let body = piece.split_once('\n').expect("a heading and a body").1;
            assert!(
                body.starts_with(FILE_START),
                "each part begins at a file header: {body}"
            );
        }
    }

    #[test]
    fn one_file_over_the_budget_is_cut_between_its_hunks() {
        let hunks: String = (1..=10)
            .map(|hunk| {
                let body: String = (1..=20).map(|line| format!("+line {line}\n")).collect();
                format!("@@ -{hunk},1 +{hunk},21 @@\n context\n{body}")
            })
            .collect();
        let whole = format!(
            "diff --git a/src/big.rs b/src/big.rs\n--- a/src/big.rs\n+++ b/src/big.rs\n{hunks}"
        );

        let pieces = split(&whole, whole.len() / 2);

        assert!(pieces.len() > 1);
        let rejoined: String = pieces
            .iter()
            .map(|piece| piece.split_once('\n').expect("a heading and a body").1)
            .collect();
        assert_eq!(rejoined, whole);
        let second = pieces[1].split_once('\n').expect("a heading and a body").1;
        assert!(
            second.starts_with(HUNK_START),
            "a file cut mid-way resumes at a hunk: {second}"
        );
    }

    #[test]
    fn one_hunk_over_the_budget_is_cut_between_its_lines() {
        let body: String = (1..=200).map(|line| format!("+line {line}\n")).collect();
        let whole = format!("@@ -0,0 +1,200 @@\n{body}");

        let pieces = split(&whole, 600);

        assert!(pieces.len() > 1);
        for piece in &pieces {
            let body = piece.split_once('\n').expect("a heading and a body").1;
            assert!(
                body.ends_with('\n'),
                "a part never ends inside a line: {body}"
            );
        }
        let rejoined: String = pieces
            .iter()
            .map(|piece| piece.split_once('\n').expect("a heading and a body").1)
            .collect();
        assert_eq!(rejoined, whole);
    }

    #[test]
    fn a_line_longer_than_the_budget_travels_whole_in_its_own_part() {
        let long = format!("+{}\n", "x".repeat(2_000));
        let whole = format!("@@ -0,0 +1,2 @@\n{long}+short\n");

        let pieces = split(&whole, 600);

        let rejoined: String = pieces
            .iter()
            .map(|piece| piece.split_once('\n').expect("a heading and a body").1)
            .collect();
        assert_eq!(rejoined, whole, "an over-long line is kept, not cut");
        assert!(
            pieces.iter().any(|piece| piece.contains(&long)),
            "the long line is whole in one part"
        );
    }

    #[test]
    fn an_assembled_diff_heads_every_patch_github_served() {
        let files = [
            ChangedFile::new("src/added.rs", FileStatus::Added, 2, 0)
                .with_patch("@@ -0,0 +1,2 @@\n+one\n+two"),
            ChangedFile::new("src/gone.rs", FileStatus::Removed, 0, 1)
                .with_patch("@@ -1 +0,0 @@\n-gone"),
            ChangedFile::new("src/moved.rs", FileStatus::Renamed, 1, 1)
                .with_patch("@@ -1 +1 @@\n-old\n+new")
                .with_previous_filename("src/was.rs"),
        ];

        let assembled = assembled(&files);

        assert_eq!(
            assembled,
            "diff --git a/src/added.rs b/src/added.rs\n--- /dev/null\n+++ \
             b/src/added.rs\n@@ -0,0 +1,2 @@\n+one\n+two\ndiff --git a/src/gone.rs \
             b/src/gone.rs\n--- a/src/gone.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-gone\ndiff --git \
             a/src/was.rs b/src/moved.rs\n--- a/src/was.rs\n+++ b/src/moved.rs\n@@ -1 +1 \
             @@\n-old\n+new\n"
        );
    }

    #[test]
    fn an_assembled_diff_says_which_files_github_sent_no_hunks_for() {
        let files = [ChangedFile::new(
            "assets/logo.png",
            FileStatus::Modified,
            0,
            0,
        )];

        let assembled = assembled(&files);

        assert!(assembled.starts_with("diff --git a/assets/logo.png b/assets/logo.png\n"));
        assert!(
            assembled.contains("GitHub sent no hunks for this file"),
            "a file with no patch says so: {assembled}"
        );
    }

    #[test]
    fn an_assembled_diff_of_nothing_is_empty() {
        assert_eq!(assembled(&[]), "");
    }

    #[test]
    fn an_assembled_diff_splits_at_its_file_headers() {
        let files: Vec<ChangedFile> = (1..=6)
            .map(|file| {
                let body: String = (1..=30).map(|line| format!("+line {line}\n")).collect();
                ChangedFile::new(format!("src/file{file}.rs"), FileStatus::Modified, 30, 0)
                    .with_patch(format!("@@ -1 +1,31 @@\n context\n{body}"))
            })
            .collect();
        let whole = assembled(&files);

        let pieces = split(&whole, whole.len() / 3);

        assert!(pieces.len() > 1);
        for piece in &pieces {
            let body = piece.split_once('\n').expect("a heading and a body").1;
            assert!(body.starts_with(FILE_START), "{body}");
        }
    }

    #[test]
    fn one_part_asking_for_changes_decides_the_whole() {
        let merged = merge(
            vec![
                verdict(Outcome::Approve, "The first half is sound.", Vec::new()),
                verdict(
                    Outcome::RequestChanges,
                    "The second half leaks.",
                    vec![finding("r1-1", "blocker")],
                ),
            ],
            1,
        )
        .expect("a verdict from two parts");

        assert_eq!(merged.outcome, Outcome::RequestChanges);
        assert_eq!(
            merged.summary,
            "Part 1 of 2: The first half is sound.\n\nPart 2 of 2: The second half leaks."
        );
        assert_eq!(merged.findings.len(), 1);
    }

    #[test]
    fn every_part_approving_approves_the_whole() {
        let merged = merge(
            vec![
                verdict(Outcome::Approve, "Sound.", Vec::new()),
                verdict(
                    Outcome::Approve,
                    "Also sound.",
                    vec![finding("r2-1", "nit")],
                ),
            ],
            2,
        )
        .expect("a verdict from two parts");

        assert_eq!(merged.outcome, Outcome::Approve);
        assert_eq!(merged.findings[0].id, "r2-1");
    }

    #[test]
    fn merged_findings_are_numbered_afresh_so_no_two_share_an_id() {
        let merged = merge(
            vec![
                verdict(
                    Outcome::RequestChanges,
                    "",
                    vec![finding("r3-1", "major"), finding("r3-2", "minor")],
                ),
                verdict(
                    Outcome::RequestChanges,
                    "",
                    vec![finding("r3-1", "blocker")],
                ),
            ],
            3,
        )
        .expect("a verdict from two parts");

        let ids: Vec<&str> = merged
            .findings
            .iter()
            .map(|finding| finding.id.as_str())
            .collect();
        assert_eq!(ids, vec!["r3-1", "r3-2", "r3-3"]);
        let titles: Vec<&str> = merged
            .findings
            .iter()
            .map(|finding| finding.title.as_str())
            .collect();
        assert_eq!(
            titles,
            vec!["finding r3-1", "finding r3-2", "finding r3-1"],
            "renumbering keeps what each finding says"
        );
    }

    #[test]
    fn more_findings_than_one_review_carries_are_cut_off_and_said_to_be() {
        let full: Vec<Finding> = (1..=MAX_FINDINGS)
            .map(|index| finding(&format!("r1-{index}"), "minor"))
            .collect();
        let merged = merge(
            vec![
                verdict(Outcome::RequestChanges, "", full),
                verdict(
                    Outcome::RequestChanges,
                    "",
                    vec![finding("r1-1", "minor"), finding("r1-2", "minor")],
                ),
            ],
            1,
        )
        .expect("a verdict from two parts");

        assert_eq!(merged.findings.len(), MAX_FINDINGS);
        assert!(
            merged
                .summary
                .contains(&format!("raised {} findings together", MAX_FINDINGS + 2)),
            "the summary says what was cut: {}",
            merged.summary
        );
    }

    #[test]
    fn merging_no_parts_reaches_no_verdict() {
        assert_eq!(merge(Vec::new(), 1), None);
    }

    #[test]
    fn a_verdict_over_part_of_a_diff_says_what_it_did_not_judge() {
        let noted = unread("Part 1 of 9: sound.", 8, 9);

        assert!(noted.starts_with("Part 1 of 9: sound.\n\n"));
        assert!(
            noted.contains("parts 9 to 9 were not judged"),
            "it names the parts it did not read: {noted}"
        );

        assert!(
            unread("", 2, 5).starts_with("This pull request's diff"),
            "a verdict with no summary is the note alone"
        );
    }

    #[test]
    fn merged_parts_keep_each_addressed_finding_once() {
        let merged = merge(
            vec![
                Verdict {
                    addressed: vec!["r1-2".to_string(), "r1-1".to_string()],
                    ..verdict(Outcome::Approve, "", Vec::new())
                },
                Verdict {
                    addressed: vec!["r1-2".to_string()],
                    ..verdict(Outcome::Approve, "", Vec::new())
                },
            ],
            2,
        )
        .expect("a verdict from two parts");

        assert_eq!(merged.addressed, vec!["r1-1", "r1-2"]);
    }
}
