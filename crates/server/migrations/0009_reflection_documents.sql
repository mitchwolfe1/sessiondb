-- Optional reflection (configured in server.toml), per-session summaries, and wiki-linked topical documents.
-- Preserves 0001_catalog.sql immutability (ADR 0018) and requires only stock PostgreSQL.

CREATE TABLE session_summaries (
    session_id uuid PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
    model text,
    last_message_seq bigint NOT NULL DEFAULT 0 CHECK (last_message_seq >= 0),
    skipped boolean NOT NULL DEFAULT false,
    skip_reason text,
    title text NOT NULL,
    venture text,
    specific_topic text,
    summary text NOT NULL,
    work_patterns text[] NOT NULL DEFAULT '{}',
    cross_cutting_surfaces jsonb NOT NULL DEFAULT '[]',
    durable_items jsonb NOT NULL DEFAULT '[]',
    key_message_ids uuid[] NOT NULL DEFAULT '{}',
    source_updated_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX session_summaries_source_updated ON session_summaries(source_updated_at DESC);

CREATE TABLE documents (
    id uuid PRIMARY KEY,
    slug text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,127}$'),
    title text NOT NULL,
    scope text NOT NULL DEFAULT '',
    kind text NOT NULL DEFAULT 'domain' CHECK (kind IN ('domain', 'cross_cutting', 'manual')),
    body_md text NOT NULL,
    version integer NOT NULL DEFAULT 1 CHECK (version >= 1),
    search_vector tsvector GENERATED ALWAYS AS (
        setweight(to_tsvector('english', coalesce(title, '')), 'A') ||
        setweight(to_tsvector('english', coalesce(scope, '')), 'B') ||
        setweight(to_tsvector('english', coalesce(body_md, '')), 'C')
    ) STORED,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX documents_search_vector ON documents USING GIN (search_vector);
CREATE INDEX documents_updated ON documents(updated_at DESC, id);

CREATE TABLE document_revisions (
    id uuid PRIMARY KEY,
    document_id uuid NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    version integer NOT NULL CHECK (version >= 1),
    title text NOT NULL,
    scope text NOT NULL,
    body_md text NOT NULL,
    change_note text NOT NULL DEFAULT '',
    trigger_kind text NOT NULL DEFAULT 'manual' CHECK (trigger_kind IN ('bootstrap', 'fast', 'slow', 'manual')),
    source_session_ids uuid[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (document_id, version)
);
CREATE INDEX document_revisions_doc_version ON document_revisions(document_id, version DESC);

CREATE TABLE document_sessions (
    document_id uuid NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    session_id uuid NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (document_id, session_id)
);
CREATE INDEX document_sessions_session ON document_sessions(session_id);

CREATE TABLE document_links (
    source_document_id uuid NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    target_document_id uuid NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    PRIMARY KEY (source_document_id, target_document_id),
    CHECK (source_document_id <> target_document_id)
);
CREATE INDEX document_links_target ON document_links(target_document_id);

CREATE TABLE reflection_runs (
    id uuid PRIMARY KEY,
    model text,
    mode text NOT NULL CHECK (mode IN ('bootstrap', 'fast', 'slow')),
    status text NOT NULL CHECK (status IN ('running', 'completed', 'failed')),
    sessions_processed integer NOT NULL DEFAULT 0,
    documents_created integer NOT NULL DEFAULT 0,
    documents_updated integer NOT NULL DEFAULT 0,
    summary text,
    error text,
    started_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz
);
CREATE INDEX reflection_runs_started ON reflection_runs(started_at DESC, id);
