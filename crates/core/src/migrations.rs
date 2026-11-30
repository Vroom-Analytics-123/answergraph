//! Schema migrations. SQLite stores rows, so none of this is part of AD-2's append contract.

/// Each entry runs once, in order, inside one transaction; `PRAGMA user_version` records how many ran.
pub(crate) const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE commands (
  id TEXT PRIMARY KEY,
  stream TEXT NOT NULL,
  expected_rev INTEGER,
  request_hash TEXT NOT NULL,
  ts_ms INTEGER NOT NULL
);
CREATE TABLE events (
  seq INTEGER PRIMARY KEY,
  id TEXT NOT NULL UNIQUE,
  cmd_id TEXT NOT NULL REFERENCES commands(id),
  type TEXT NOT NULL,
  schema_version INTEGER NOT NULL,
  ts_ms INTEGER NOT NULL,
  actor_ref TEXT,
  stream TEXT NOT NULL,
  stream_rev INTEGER NOT NULL,
  payload TEXT NOT NULL,
  UNIQUE (stream, stream_rev)
);
CREATE TRIGGER events_append_only_update BEFORE UPDATE ON events
BEGIN SELECT RAISE(ABORT, 'events are append-only'); END;
CREATE TRIGGER events_append_only_delete BEFORE DELETE ON events
BEGIN SELECT RAISE(ABORT, 'events are append-only'); END;
CREATE TRIGGER commands_append_only_update BEFORE UPDATE ON commands
BEGIN SELECT RAISE(ABORT, 'commands are append-only'); END;
CREATE TRIGGER commands_append_only_delete BEFORE DELETE ON commands
BEGIN SELECT RAISE(ABORT, 'commands are append-only'); END;

CREATE TABLE claims (
  claim_id TEXT PRIMARY KEY,
  subject TEXT NOT NULL,
  predicate TEXT NOT NULL,
  value TEXT NOT NULL,
  unit TEXT,
  qualifiers TEXT NOT NULL,
  seq INTEGER NOT NULL
);
-- One selected claim per (subject, predicate, qualifiers); superseded rows stay for history.
-- The selected claim per assertion key, with the value and qualifiers it was selected with.
CREATE TABLE assertions (
  assertion_key TEXT PRIMARY KEY,
  claim_id TEXT NOT NULL,
  state TEXT,
  value TEXT NOT NULL,
  qualifiers TEXT NOT NULL,
  set_at_seq INTEGER NOT NULL
);
CREATE TABLE dependencies (
  guide_id TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('claim', 'predicate')),
  key TEXT NOT NULL,
  PRIMARY KEY (guide_id, kind, key)
);
CREATE TABLE private_identities (
  actor_ref TEXT PRIMARY KEY,
  display_name TEXT NOT NULL
);
"#,
    r#"
-- Story 2.4: an extraction records that a snapshot's exact content was processed, keyed by its
-- content hash, in the same transaction as the batch it produced. It is not event payload, so the
-- log keeps only validated claims and their evidence.
CREATE TABLE content_markers (
  stream TEXT NOT NULL,
  content_hash TEXT NOT NULL,
  seq INTEGER NOT NULL,
  PRIMARY KEY (stream, content_hash)
);
"#,
];
