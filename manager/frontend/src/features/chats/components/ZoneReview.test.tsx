import { describe, expect, it } from 'bun:test';
import { render, screen } from '@testing-library/react';
import type { PullRequestReview, PullRequestReviewFinding } from '../types';
import { ZoneReview } from './ZoneReview';

const finding: PullRequestReviewFinding = {
  id: 'r1-1',
  severity: 'major',
  file: 'src/cart.ts',
  line: 3,
  title: 'Tax is ignored',
  detail: 'Add it.',
};

function review(overrides: Partial<PullRequestReview>): PullRequestReview {
  return {
    phase: 'reviewed',
    reviewer: 'gemma3:27b',
    verdict: 'approve',
    summary: null,
    findings: [],
    reason: null,
    reviewed_at: '2026-11-05T10:05:00Z',
    ...overrides,
  };
}

describe('ZoneReview', () => {
  it('says the review is pending before it starts, and reviewing while it runs', () => {
    for (const [phase, text] of [
      ['waiting', 'Review pending'],
      ['reviewing', 'Reviewing'],
    ] as const) {
      const { unmount } = render(<ZoneReview review={review({ phase, verdict: null })} />);

      const chip = screen.getByRole('img', { name: new RegExp(`^${text}:`) });
      expect(chip).toHaveTextContent(text);
      expect(chip).toHaveClass('is-pending');
      unmount();
    }
  });

  it('says a review that found nothing found nothing', () => {
    render(<ZoneReview review={review({})} />);

    const chip = screen.getByRole('img', { name: 'Reviewed: no findings' });
    expect(chip).toHaveTextContent('Reviewed');
    expect(chip).toHaveClass('is-clean');
  });

  it('counts what a review found', () => {
    render(
      <ZoneReview
        review={review({
          verdict: 'request_changes',
          findings: [finding, { ...finding, id: 'r1-2' }],
        })}
      />
    );

    const chip = screen.getByRole('img', { name: 'Reviewed: 2 findings' });
    expect(chip).toHaveTextContent('2 findings');
    expect(chip).toHaveClass('is-findings');
  });

  it('counts a single finding in the singular', () => {
    render(<ZoneReview review={review({ findings: [finding] })} />);

    expect(screen.getByRole('img', { name: 'Reviewed: 1 finding' })).toHaveTextContent('1 finding');
  });

  it('names why a review failed', () => {
    render(
      <ZoneReview
        review={review({ phase: 'failed', verdict: null, reason: 'no reviewer model answered' })}
      />
    );

    const chip = screen.getByRole('img', { name: 'Review failed: no reviewer model answered' });
    expect(chip).toHaveClass('is-failed');
  });

  it('shows nothing when a bot reviewed the head or the review is off', () => {
    const { rerender } = render(<ZoneReview review={review({ phase: 'bot' })} />);
    expect(screen.queryByRole('img')).toBeNull();

    rerender(<ZoneReview review={null} />);
    expect(screen.queryByRole('img')).toBeNull();
  });
});
