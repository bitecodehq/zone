import type { PullRequestReview } from '../types';
import { reviewReading } from '../utils/pullRequests';

export interface ZoneReviewProps {
  review: PullRequestReview | null;
}

export function ZoneReview({ review }: ZoneReviewProps) {
  const reading = reviewReading(review);
  if (!reading) return null;
  return (
    <span
      className={`chat-change-review is-${reading.signal}`}
      role="img"
      aria-label={reading.label}
      title={reading.label}
    >
      {reading.text}
    </span>
  );
}
