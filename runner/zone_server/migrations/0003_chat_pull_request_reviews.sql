CREATE TABLE chat_pull_request_reviews (
    id uuid DEFAULT gen_random_uuid() NOT NULL PRIMARY KEY,
    pull_request_id uuid NOT NULL REFERENCES chat_pull_requests(id) ON DELETE CASCADE,
    head text NOT NULL,
    phase text DEFAULT 'waiting'::text NOT NULL,
    checks_passed_at timestamp with time zone DEFAULT now() NOT NULL,
    attempts integer DEFAULT 0 NOT NULL,
    started_at timestamp with time zone,
    heartbeat_at timestamp with time zone,
    reviewer text,
    verdict text,
    summary text,
    findings jsonb DEFAULT '[]'::jsonb NOT NULL,
    reason text,
    reviewed_at timestamp with time zone,
    CONSTRAINT chat_pull_request_reviews_phase_check CHECK ((phase = ANY (ARRAY['waiting'::text, 'bot'::text, 'reviewing'::text, 'reviewed'::text, 'failed'::text]))),
    CONSTRAINT chat_pull_request_reviews_verdict_check CHECK (((verdict IS NULL) OR (verdict = ANY (ARRAY['approve'::text, 'request_changes'::text])))),
    CONSTRAINT chat_pull_request_reviews_findings_check CHECK ((jsonb_typeof(findings) = 'array'::text))
);
CREATE UNIQUE INDEX chat_pull_request_reviews_head_key ON chat_pull_request_reviews (pull_request_id, head);

ALTER TABLE chat_pull_requests ADD COLUMN auto_merge boolean DEFAULT false NOT NULL;
ALTER TABLE chat_pull_requests ADD COLUMN merged_at timestamp with time zone;
