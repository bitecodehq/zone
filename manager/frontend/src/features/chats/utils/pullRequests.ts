import type {
  ChatPullRequest,
  PullRequestConnection,
  PullRequestReview,
  PullRequestStatus,
  PullRequestThreads,
} from '../types';

export const UNCREDENTIALED_HINT = 'No connected GitHub source holds a credential for it.';
export const DISCONNECTED_HINT =
  'The GitHub connection it was reached through was removed or suspended. Reconnect GitHub.';
export const UNAVAILABLE_HINT = 'GitHub is temporarily unreachable. Try again in a moment.';
export const OFFLINE_HINT = 'This chat is offline, so Zone does not ask GitHub about it.';
export const READ_ONLY_HINT = 'Needs write access to this workspace.';
export const AUTO_MERGE_HINT = 'GitHub merges it once its checks and reviews pass.';
export const AUTO_MERGE_HELD_HINT =
  "Zone merges it once its checks pass and Zone's review of its head finds nothing to change.";
export const AUTO_FIXING_HINT =
  'A run is working on its branch now, and pushes what it changes when it finishes.';

export type PullRequestKind =
  | 'merged'
  | 'closed'
  | 'draft'
  | 'conflicted'
  | 'failing'
  | 'pending'
  | 'passing'
  | 'open'
  | 'unknown';

export const PULL_REQUEST_KIND_LABELS: Record<PullRequestKind, string> = {
  merged: 'Merged',
  closed: 'Closed',
  draft: 'Draft',
  conflicted: 'Has merge conflicts',
  failing: 'Checks failing',
  pending: 'Checks running',
  passing: 'Checks passing',
  open: 'Open',
  unknown: 'Status unavailable',
};

export function pullRequestKind(pullRequest: ChatPullRequest): PullRequestKind {
  const status = pullRequest.status;
  if (!status) return 'unknown';
  if (status.state === 'merged') return 'merged';
  if (status.state === 'closed') return 'closed';
  if (status.draft) return 'draft';
  // A conflicted branch cannot merge whatever its checks say, so it never takes a check mark.
  if (status.mergeable === 'conflicted') return 'conflicted';
  if (status.checks === 'failing') return 'failing';
  if (status.checks === 'pending') return 'pending';
  if (status.checks === 'passing') return 'passing';
  return 'open';
}

export type MergeSignal = 'ready' | 'waiting' | 'conflicted';

export interface MergeReading {
  signal: MergeSignal;
  label: string;
}

/** Whether an open pull request can merge as it stands, for its status dot. */
export function mergeReading(status: PullRequestStatus | null): MergeReading | null {
  if (status?.state !== 'open' || status.draft) return null;
  switch (status.mergeable) {
    case 'clean':
      return { signal: 'ready', label: 'Ready to merge' };
    case 'blocked':
      return { signal: 'waiting', label: 'Merging is blocked' };
    case 'behind':
      return { signal: 'waiting', label: 'Behind its base branch' };
    case 'unstable':
      return { signal: 'waiting', label: 'Some checks are not passing' };
    case 'conflicted':
      return { signal: 'conflicted', label: 'Has merge conflicts' };
    default:
      return null;
  }
}

export interface ReviewCounts {
  comments: number | null;
  threads: PullRequestThreads | null;
}

/** Names whichever of the comment and review thread counts were read, each pluralised on its own count. */
export function threadsLabel({ comments, threads }: ReviewCounts): string {
  const parts: string[] = [];
  if (comments !== null) {
    parts.push(`${comments} ${comments === 1 ? 'comment' : 'comments'}`);
  }
  if (threads !== null) {
    const noun = threads.open === 1 ? 'review thread' : 'review threads';
    parts.push(`${threads.open} open ${noun}`, `${threads.resolved} resolved`);
  }
  return parts.join(', ');
}

export type ReviewSignal = 'pending' | 'clean' | 'findings' | 'failed';

export interface ReviewReading {
  signal: ReviewSignal;
  /** What the chip says. */
  text: string;
  /** What it means, for its tooltip and for assistive technology. */
  label: string;
}

function counted(count: number, noun: string): string {
  return `${count} ${count === 1 ? noun : `${noun}s`}`;
}

/**
 * Zone's independent review of a pull request's head, for the chip beside its review threads.
 * Nothing when the review is off, or a review bot reviewed the head, since the bot's review
 * stands and the thread chip already shows it.
 */
export function reviewReading(review: PullRequestReview | null): ReviewReading | null {
  if (!review) return null;
  switch (review.phase) {
    case 'bot':
      return null;
    case 'waiting':
      return {
        signal: 'pending',
        text: 'Review pending',
        label:
          'Review pending: Zone reviews this head once its checks pass and a review bot has had its chance to',
      };
    case 'reviewing':
      return {
        signal: 'pending',
        text: 'Reviewing',
        label: 'Reviewing: Zone is reviewing this head',
      };
    case 'failed':
      return {
        signal: 'failed',
        text: 'Review failed',
        label: `Review failed: ${review.reason ?? 'Zone could not review this head'}`,
      };
    case 'reviewed': {
      const found = review.findings.length;
      if (found > 0) {
        const text = counted(found, 'finding');
        return { signal: 'findings', text, label: `Reviewed: ${text}` };
      }
      if (review.verdict === 'approve') {
        return { signal: 'clean', text: 'Reviewed', label: 'Reviewed: no findings' };
      }
      return {
        signal: 'findings',
        text: 'Changes requested',
        label: 'Reviewed: changes requested',
      };
    }
  }
}

export function pullRequestTitle(pullRequest: ChatPullRequest): string {
  return pullRequest.title?.trim() || `Pull request #${pullRequest.number}`;
}

export function pullRequestName(pullRequest: ChatPullRequest): string {
  return `${pullRequest.repo} #${pullRequest.number}`;
}

const CONNECTION_HINTS: Record<Exclude<PullRequestConnection, 'credentialed'>, string> = {
  uncredentialed: UNCREDENTIALED_HINT,
  disconnected: DISCONNECTED_HINT,
  unavailable: UNAVAILABLE_HINT,
  offline: OFFLINE_HINT,
};

/** Why GitHub cannot be asked about the pull request, or nothing when it can. */
export function connectionHint({ credentialed, connection }: ChatPullRequest): string | undefined {
  if (credentialed) {
    return undefined;
  }
  return connection === 'credentialed' ? UNCREDENTIALED_HINT : CONNECTION_HINTS[connection];
}
