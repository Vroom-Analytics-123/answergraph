use crate::clock::{Clock, SystemClock};
use crate::migrations::MIGRATIONS;
use crate::payloads::NewEvent;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

/// A durable, ordered event as stored. Only the store assigns these fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Envelope {
    pub seq: i64,
    pub id: String,
    pub event_type: String,
    pub schema_version: i64,
    pub ts_ms: i64,
    pub actor_ref: Option<String>,
    pub stream: String,
    pub stream_rev: i64,
    pub payload: Value,
}

/// The outcome of folding events from empty up to a watermark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub watermark: i64,
    pub hash: String,
}

#[derive(Debug)]
pub enum AppendError {
    /// A retried command was already stored with this key and this exact request.
    Replayed(Vec<Envelope>),
    /// The event or its stored row is invalid; `index` is the 0-based position in the batch.
    Schema { index: usize, message: String },
    /// Personal data belongs in private tables, not in payloads or actor references.
    Privacy { field: String },
    /// The stream was not at `expected` when this command ran.
    Conflict { expected: Option<i64>, actual: i64 },
    /// The idempotency key already stored a different command.
    IdempotencyConflict { key: String },
    /// The store rejected the write; nothing was committed.
    Store(StoreError),
}

impl fmt::Display for AppendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Replayed(events) => {
                write!(f, "command already applied ({} events)", events.len())
            }
            Self::Schema { index, message } => write!(f, "event {index}: {message}"),
            Self::Privacy { field } => write!(f, "payload field {field:?} carries personal data"),
            Self::Conflict {
                expected: Some(expected),
                actual,
            } => write!(f, "stream is at revision {actual}, expected {expected}"),
            Self::Conflict {
                expected: None,
                actual,
            } => write!(f, "stream is at revision {actual}, expected empty"),
            Self::IdempotencyConflict { key } => write!(
                f,
                "idempotency key {key:?} was used for a different command"
            ),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for AppendError {}

impl From<rusqlite::Error> for AppendError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(StoreError(error.to_string()))
    }
}

impl From<StoreError> for AppendError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

#[derive(Debug)]
pub struct StoreError(pub String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

/// SHA-256 of a JSON value with object keys sorted: the identity of a projection snapshot.
pub fn hash_json(value: &Value) -> String {
    fn canonical(value: &Value, out: &mut String) {
        match value {
            Value::Object(map) => {
                let mut keys = map.keys().collect::<Vec<_>>();
                keys.sort();
                out.push('{');
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push(':');
                    canonical(&map[key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    canonical(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut text = String::new();
    canonical(value, &mut text);
    format!("{:x}", Sha256::digest(text))
}

/// The folded state of the whole log. Every later projection hash hashes this shape:
/// `{ "claims": [[key, state], ...], "assertions": ..., "dependencies": ..., "contributions": ... }`, sorted by key.
#[derive(Default)]
struct Fold {
    claims: BTreeMap<String, Value>,
    assertions: BTreeMap<String, Value>,
    dependencies: BTreeMap<String, Value>,
    contributions: BTreeMap<String, Value>,
    // Bookkeeping, not state: each award's declared points, so a revocation settles it in any order.
    awarded: BTreeMap<String, i64>,
}

impl Fold {
    fn apply(&mut self, event: &Envelope) {
        let payload = &event.payload;
        match event.event_type.as_str() {
            "claim_observed" => {
                // An observation is immutable and identified by its claim id; selection lives in `assertions`.
                let Some(claim_id) = payload["claim_id"].as_str() else {
                    return;
                };
                self.claims.insert(
                    claim_id.into(),
                    json!({
                        "subject": payload["subject"],
                        "predicate": payload["predicate"],
                        "value": payload["value"],
                        "unit": payload.get("unit").cloned().unwrap_or(Value::Null),
                        // Qualifiers are part of what an assertion selects; a revert must restore them.
                        "qualifiers": payload.get("qualifiers").cloned().unwrap_or_else(|| json!({})),
                        "seq": event.seq,
                    }),
                );
                if let Some(assertion) = payload.get("assertion") {
                    self.select(
                        assertion["key"].as_str().unwrap_or(claim_id),
                        claim_id,
                        assertion.get("state").cloned().unwrap_or(Value::Null),
                        payload,
                        event.seq,
                    );
                }
            }
            "claim_assertion_reverted" => {
                let key = payload["assertion_key"].as_str().unwrap_or_default();
                let Some(claim_id) = payload["claim_id"].as_str() else {
                    return;
                };
                // The original observation is still in the log: select it again with its own value.
                if let Some(claim) = self.claims.get(claim_id).cloned() {
                    self.select(key, claim_id, json!("sourced"), &claim, event.seq);
                }
            }
            "guide_created" => {
                let guide = payload["guide_id"].as_str().unwrap_or_default();
                let entry = self
                    .dependencies
                    .entry(guide.into())
                    .or_insert_with(|| json!({ "claims": [], "predicates": [] }));
                for (field, list) in [
                    ("depends_on_claims", "claims"),
                    ("depends_on_predicates", "predicates"),
                ] {
                    for item in payload
                        .get(field)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        entry[list].as_array_mut().unwrap().push(item.clone());
                    }
                }
            }
            "points_awarded" => {
                // Derived like every other projection: an award's entry is keyed by its own event id.
                self.awarded.insert(
                    event.id.clone(),
                    payload["points"].as_i64().unwrap_or_default(),
                );
                self.contributions.insert(
                    event.id.clone(),
                    json!({ "claim_id": payload["claim_id"], "decision_id": payload["decision_id"], "points": payload["points"] }),
                );
            }
            "points_revoked" => {
                // A revocation settles the award it names to zero, before or after the award was applied.
                let Some(award) = payload["compensates"].as_str() else {
                    return;
                };
                if let Some(entry) = self.contributions.get_mut(award) {
                    entry["points"] = json!(0);
                } else {
                    let points = self.awarded.get(award).copied().unwrap_or_default();
                    self.contributions.insert(
                        award.to_owned(),
                        json!({ "claim_id": payload.get("claim_id").cloned().unwrap_or(Value::Null), "decision_id": payload.get("decision_id").cloned().unwrap_or(Value::Null), "points": 0 - points }),
                    );
                }
            }
            _ => {}
        }
    }

    /// The selected claim per assertion key: value from the observed claim, qualifiers as declared.
    /// Selection state (`sourced`/`disputed`/...) is a status input kept on the row, outside the hash;
    /// the sequence orders updates for the projection table and is not hash state either.
    fn select(&mut self, key: &str, claim_id: &str, _state: Value, observed: &Value, seq: i64) {
        self.assertions.insert(
            key.into(),
            json!({
                "claim_id": claim_id,
                "seq": seq,
                "value": observed["value"],
                "qualifiers": observed.get("qualifiers").cloned().unwrap_or_else(|| json!({})),
            }),
        );
    }

    fn snapshot(&self) -> Value {
        let mut state = Map::new();
        for (name, map) in [
            ("claims", &self.claims),
            ("assertions", &self.assertions),
            ("dependencies", &self.dependencies),
            ("contributions", &self.contributions),
        ] {
            let mut entries = map
                .iter()
                .map(|(key, value)| {
                    let mut value = value.clone();
                    // The row's sequence orders updates; it is not projection state.
                    if let Some(object) = value.as_object_mut() {
                        object.remove("seq");
                    }
                    json!([key, value])
                })
                .collect::<Vec<_>>();
            entries.sort_by(|left, right| left[0].as_str().cmp(&right[0].as_str()));
            state.insert(name.into(), Value::Array(entries));
        }
        Value::Object(state)
    }

    fn hash(&self) -> String {
        hash_json(&self.snapshot())
    }
}

/// The append-only event store (AD-2). One SQLite database in WAL mode is the only authority.
///
/// Writes hold the store lock and its connection, so they are durable before they return; reads open
/// their own short-lived connection and see the last committed snapshot without waiting for a writer.
/// A write that rides an append's transaction; its error rolls the batch back.
type Inside<'a> = dyn Fn(&Connection, &[Envelope]) -> Result<(), AppendError> + 'a;

pub struct EventStore {
    path: String,
    writer: Mutex<Connection>,
    clock: Box<dyn Clock>,
    provider_calls: AtomicU64,
}

impl EventStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::open_with_clock(path, Box::new(SystemClock))
    }

    pub fn open_with_clock(
        path: impl AsRef<Path>,
        clock: Box<dyn Clock>,
    ) -> Result<Self, StoreError> {
        let path = path
            .as_ref()
            .to_str()
            .ok_or_else(|| StoreError("database path is not UTF-8".into()))?
            .to_owned();
        let store = Self {
            writer: Mutex::new(connect(&path)?),
            path,
            clock,
            provider_calls: AtomicU64::new(0),
        };
        store.migrate()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::open_in_memory_with_clock(Box::new(SystemClock))
    }

    /// A shared-cache in-memory database with the same behavior as an on-disk one.
    pub fn open_in_memory_with_clock(clock: Box<dyn Clock>) -> Result<Self, StoreError> {
        static NEXT: AtomicI64 = AtomicI64::new(0);
        let name = NEXT.fetch_add(1, Ordering::SeqCst);
        let path = format!("file:answergraph-memory-{name}?mode=memory&cache=shared");
        let store = Self {
            writer: Mutex::new(connect(&path)?),
            path,
            clock,
            provider_calls: AtomicU64::new(0),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<(), StoreError> {
        self.transaction(|tx| {
            let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
                tx.execute_batch(migration)?;
                tx.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
            }
            Ok(())
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Hold the store's writer until the guard drops, then append through it: a test seam proving
    /// that concurrent writers queue and receive consecutive sequence numbers.
    #[doc(hidden)]
    pub fn hold_writer(&self) -> WriterHold<'_> {
        WriterHold {
            store: self,
            guard: self.lock(),
        }
    }

    fn read<T>(
        &self,
        query: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        let connection = connect(&self.path)?;
        query(&connection).map_err(|error| StoreError(error.to_string()))
    }

    /// One immediate transaction (writers wait for each other, then fail rather than interleave), committed as a unit.
    fn transaction<T>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, StoreError> {
        self.in_transaction(|tx| Ok(Ok(work(tx)?)))
    }

    /// Like `transaction`, but `work` may report a domain outcome instead of a SQL error; either way one commit or rollback.
    fn in_transaction<T, E: From<StoreError>>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<Result<T, E>>,
    ) -> Result<T, E> {
        let mut writer = self.lock();
        let tx = writer
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| E::from(StoreError(error.to_string())))?;
        let outcome = work(&tx).map_err(|error| StoreError(error.to_string()))?;
        match outcome {
            Ok(value) => {
                tx.commit().map_err(|error| StoreError(error.to_string()))?;
                Ok(value)
            }
            Err(error) => Err(error),
        }
    }

    /// A stable event id for the `index`-th event of the command `idem_key`, so a domain command
    /// (award id, compensation target) can refer to an event before it is appended.
    pub fn event_id(idem_key: &str, index: usize) -> String {
        format!("{idem_key}#{index}")
    }

    /// Append `events` to `stream` as one command (AD-2).
    ///
    /// `expected_rev` must equal the stream's current revision (`Some(0)` or `None` for an empty stream).
    /// A retry with the same `idem_key` and the same request returns [`AppendError::Replayed`] with the
    /// original events and writes nothing; the same key with a different request is an idempotency
    /// conflict. Events, projections, dependencies and the private identity commit in one transaction,
    /// or nothing does.
    pub fn append(
        &self,
        stream: &str,
        expected_rev: Option<i64>,
        events: Vec<NewEvent>,
        idem_key: &str,
    ) -> Result<Vec<Envelope>, AppendError> {
        if stream.trim().is_empty() {
            return Err(StoreError("stream must be named".into()).into());
        }
        if idem_key.trim().is_empty() {
            return Err(StoreError("idempotency key must be named".into()).into());
        }
        if events.is_empty() {
            return Err(StoreError("a command needs at least one event".into()).into());
        }
        let expected = expected_rev.unwrap_or(0);
        if expected < 0 {
            return Err(StoreError("expected revision cannot be negative".into()).into());
        }
        for (index, event) in events.iter().enumerate() {
            validate(index, event)?;
        }
        let ts_ms = self.clock.now_ms();
        let mut writer = self.lock();
        Self::append_locked(
            &mut writer,
            stream,
            expected,
            expected_rev,
            &events,
            idem_key,
            ts_ms,
        )
    }

    /// Append a command that processed `content_hash` of `stream`, and record that marker in the
    /// same transaction: either the batch and its marker commit together or neither does. A
    /// repeated command with the same request replays its stored events, as [`Self::append`] does.
    pub fn append_content(
        &self,
        stream: &str,
        events: Vec<NewEvent>,
        idem_key: &str,
        content_hash: &str,
    ) -> Result<Vec<Envelope>, AppendError> {
        if stream.trim().is_empty() {
            return Err(StoreError("stream must be named".into()).into());
        }
        if idem_key.trim().is_empty() || content_hash.trim().is_empty() {
            return Err(StoreError("idempotency key and content hash must be named".into()).into());
        }
        if events.is_empty() {
            return Err(StoreError("a command needs at least one event".into()).into());
        }
        for (index, event) in events.iter().enumerate() {
            validate(index, event)?;
        }
        let ts_ms = self.clock.now_ms();
        let mut writer = self.lock();
        // The marker is written inside the same immediate transaction the events commit in: if it
        // fails, the batch rolls back with it and nothing is recorded.
        Self::append_locked_with(
            &mut writer,
            stream,
            0,
            None,
            &events,
            idem_key,
            ts_ms,
            &|tx, written| {
                let Some(first) = written.first() else {
                    return Ok(());
                };
                tx.execute(
                    "INSERT INTO content_markers (stream, content_hash, seq) VALUES (?1, ?2, ?3)",
                    params![stream, content_hash, first.seq],
                )
                .map_err(|error| AppendError::Store(StoreError(error.to_string())))?;
                Ok(())
            },
        )
    }

    /// Record that `stream`'s `content_hash` was processed and needed no event: the marker alone,
    /// in its own immediate transaction. A repeated call is a no-op.
    pub fn mark_content_processed(
        &self,
        stream: &str,
        content_hash: &str,
    ) -> Result<(), AppendError> {
        if stream.trim().is_empty() {
            return Err(StoreError("stream must be named".into()).into());
        }
        if content_hash.trim().is_empty() {
            return Err(StoreError("content hash must be named".into()).into());
        }
        let mut writer = self.lock();
        let tx = writer.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO content_markers (stream, content_hash, seq) VALUES (?1, ?2, ?3)",
            params![stream, content_hash, 0],
        )
        .map_err(|error| AppendError::Store(StoreError(error.to_string())))?;
        tx.commit()?;
        Ok(())
    }

    /// Append while holding the store's writer, for callers that already hold it (and for the test seam).
    fn append_locked(
        writer: &mut Connection,
        stream: &str,
        expected: i64,
        declared: Option<i64>,
        events: &[NewEvent],
        idem_key: &str,
        ts_ms: i64,
    ) -> Result<Vec<Envelope>, AppendError> {
        Self::append_locked_with(
            writer,
            stream,
            expected,
            declared,
            events,
            idem_key,
            ts_ms,
            &|_, _| Ok(()),
        )
    }

    /// [`EventStore::append_locked`] with a write that belongs to the same transaction: `inside`
    /// runs after the batch is written and before the commit, so its failure rolls the batch back.
    #[allow(clippy::too_many_arguments)]
    fn append_locked_with(
        writer: &mut Connection,
        stream: &str,
        expected: i64,
        declared: Option<i64>,
        events: &[NewEvent],
        idem_key: &str,
        ts_ms: i64,
        inside: &Inside,
    ) -> Result<Vec<Envelope>, AppendError> {
        let request = events
            .iter()
            .map(|event| json!({ "type": event.event_type(), "payload": event.payload() }))
            .collect::<Vec<_>>();
        let request_hash =
            hash_json(&json!({ "stream": stream, "expected_rev": expected, "events": request }));
        let actor_ref = events.iter().find_map(|event| {
            event
                .payload()
                .get("actor_ref")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        let tx = writer.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let outcome = append_command(
            &tx,
            stream,
            expected,
            declared,
            events,
            idem_key,
            &request_hash,
            actor_ref.as_deref(),
            ts_ms,
        )?;
        // A failed or replayed command has nothing for `inside` to accompany.
        let written = outcome?;
        inside(&tx, &written)?;
        tx.commit()?;
        Ok(written)
    }

    /// All events in `seq` order.
    pub fn read_all(&self) -> Result<Vec<Envelope>, StoreError> {
        self.read(|connection| read_events(connection, None, None, None))
    }

    /// Events strictly after `seq`, up to and including `watermark` when given.
    pub fn read_since(
        &self,
        seq: i64,
        watermark: Option<i64>,
    ) -> Result<Vec<Envelope>, StoreError> {
        self.read(|connection| read_events(connection, None, Some(seq), watermark))
    }

    pub fn high_watermark(&self) -> i64 {
        self.read(|connection| {
            connection.query_row("SELECT COALESCE(MAX(seq), 0) FROM events", [], |row| {
                row.get(0)
            })
        })
        .unwrap_or(0)
    }

    pub fn stream_len(&self, stream: &str) -> Result<i64, StoreError> {
        self.read(|connection| stream_rev(connection, stream))
    }

    /// Fold events from empty up to `watermark` and hash the result. Touches no provider.
    pub fn replay_to(&self, watermark: i64) -> Result<Replay, StoreError> {
        let mut fold = Fold::default();
        for event in self.read_since(0, Some(watermark))? {
            fold.apply(&event);
        }
        Ok(Replay {
            watermark,
            hash: fold.hash(),
        })
    }

    /// Hash of the projection folded from the online projection tables at the current watermark.
    pub fn projection_hash(&self) -> Result<String, StoreError> {
        let fold = self.read(fold_from_tables)?;
        let watermark = self.high_watermark();
        Ok(Replay {
            watermark,
            hash: fold.hash(),
        }
        .hash)
    }

    pub fn selected_assertion(&self, key: &str) -> Result<Value, StoreError> {
        self.read(|connection| {
            connection.query_row(
                "SELECT a.claim_id, a.state, c.subject, c.predicate, a.value, c.unit, a.qualifiers FROM assertions a JOIN claims c USING (claim_id) WHERE a.assertion_key = ?1",
                [key],
                |row| {
                    Ok(json!({
                        "claim_id": row.get::<_, String>(0)?,
                        "state": row.get::<_, Option<String>>(1)?,
                        "subject": row.get::<_, String>(2)?,
                        "predicate": row.get::<_, String>(3)?,
                        "value": parse_text_json(row.get::<_, String>(4)?)?,
                        "unit": row.get::<_, Option<String>>(5)?,
                        "qualifiers": parse_text_json(row.get::<_, String>(6)?)?,
                    }))
                },
            )
        })
    }

    /// Observations stored: one row per claim id.
    pub fn claim_count(&self) -> Result<i64, StoreError> {
        self.read(|connection| {
            connection.query_row("SELECT COUNT(*) FROM claims", [], |row| row.get(0))
        })
    }

    /// Claim counts with `PRAGMA recursive_triggers` on and off, on a fresh connection.
    pub fn count_with_and_without_recursive_triggers(&self) -> Result<(i64, i64), StoreError> {
        self.read(|connection| {
            connection.execute_batch("PRAGMA recursive_triggers = ON")?;
            let on = count_selected_claims(connection)?;
            connection.execute_batch("PRAGMA recursive_triggers = OFF")?;
            Ok((on, count_selected_claims(connection)?))
        })
    }

    pub fn set_recursive_triggers(&self, enabled: bool) -> Result<(), StoreError> {
        self.lock()
            .execute_batch(&format!(
                "PRAGMA recursive_triggers = {}",
                if enabled { "ON" } else { "OFF" }
            ))
            .map_err(|error| StoreError(error.to_string()))
    }

    /// The private display name for an actor reference; creates the actor's private row on first use.
    /// Private data is expected here (and only here); detachable: redaction deletes this row and no history changes.
    pub fn private_display_name(
        &self,
        actor_ref: &str,
        display_name: &str,
    ) -> Result<String, StoreError> {
        self.transaction(|tx| {
            tx.execute("INSERT INTO private_identities (actor_ref, display_name) VALUES (?1, ?2) ON CONFLICT (actor_ref) DO NOTHING", params![actor_ref, display_name])?;
            tx.query_row("SELECT display_name FROM private_identities WHERE actor_ref = ?1", [actor_ref], |row| row.get(0))
        })
    }

    /// How many private identity rows exist: proves private data is detachable from the log.
    pub fn private_actor_count(&self) -> Result<i64, StoreError> {
        self.read(|connection| {
            connection.query_row("SELECT COUNT(*) FROM private_identities", [], |row| {
                row.get(0)
            })
        })
    }

    pub fn redact_private_identity(&self, actor_ref: &str) -> Result<(), StoreError> {
        self.transaction(|tx| {
            tx.execute(
                "DELETE FROM private_identities WHERE actor_ref = ?1",
                [actor_ref],
            )
            .map(|_| ())
        })
    }

    /// Provenance for trace and usage stories (1.3). Always zero here: this crate never calls a provider.
    pub fn provider_calls(&self) -> u64 {
        self.provider_calls.load(Ordering::SeqCst)
    }

    /// Every stored event as one JSON object per line, with ids, in `seq` order.
    pub fn dump_jsonl(&self) -> Result<String, StoreError> {
        self.read(|connection| {
            let mut statement = connection.prepare("SELECT seq, id, type, schema_version, ts_ms, actor_ref, stream, stream_rev, payload FROM events ORDER BY seq")?;
            let rows = statement.query_map([], |row| {
                Ok(json!({
                    "seq": row.get::<_, i64>(0)?,
                    "id": row.get::<_, String>(1)?,
                    "type": row.get::<_, String>(2)?,
                    "schema_version": row.get::<_, i64>(3)?,
                    "ts_ms": row.get::<_, i64>(4)?,
                    "actor_ref": row.get::<_, Option<String>>(5)?,
                    "stream": row.get::<_, String>(6)?,
                    "stream_rev": row.get::<_, i64>(7)?,
                    "payload": parse_text_json(row.get::<_, String>(8)?)?,
                }))
            })?;
            let mut text = rows.collect::<rusqlite::Result<Vec<_>>>()?.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
            text.push('\n');
            Ok(text)
        })
    }

    /// Rebuild a database at `path` from `dump_jsonl`, keeping ids, times, streams and sequences so replay
    /// resumes at the same watermark. Each restored row keeps the command record that produced it.
    pub fn restore_from_jsonl(path: impl AsRef<Path>, jsonl: &str) -> Result<(), StoreError> {
        let events = jsonl
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                serde_json::from_str::<Value>(line).map_err(|error| StoreError(error.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // A dump is untrusted input: every row passes the same rules an append applies, ids regenerate from
        // the command id and position, and no row may claim an actor reference its payload does not carry.
        let mut envelopes = Vec::with_capacity(events.len());
        let mut positions = std::collections::BTreeMap::<String, usize>::new();
        for (index, event) in events.iter().enumerate() {
            let line = index + 1;
            let name = event["type"]
                .as_str()
                .ok_or_else(|| StoreError(format!("line {line}: type is required")))?;
            let new = NewEvent::new(name, event["payload"].clone());
            validate(index, &new).map_err(|error| StoreError(format!("line {line}: {error}")))?;
            let envelope = Envelope {
                seq: event["seq"]
                    .as_i64()
                    .ok_or_else(|| StoreError(format!("line {line}: seq is required")))?,
                id: event["id"]
                    .as_str()
                    .ok_or_else(|| StoreError(format!("line {line}: id is required")))?
                    .to_owned(),
                event_type: name.to_owned(),
                schema_version: event["schema_version"].as_i64().unwrap_or(1),
                ts_ms: event["ts_ms"]
                    .as_i64()
                    .ok_or_else(|| StoreError(format!("line {line}: ts_ms is required")))?,
                actor_ref: new
                    .payload()
                    .get("actor_ref")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                stream: event["stream"]
                    .as_str()
                    .ok_or_else(|| StoreError(format!("line {line}: stream is required")))?
                    .to_owned(),
                stream_rev: event["stream_rev"]
                    .as_i64()
                    .ok_or_else(|| StoreError(format!("line {line}: stream_rev is required")))?,
                payload: event["payload"].clone(),
            };
            if envelope.seq != index as i64 + 1 {
                return Err(StoreError(format!(
                    "line {line}: seq must be contiguous from 1, got {}",
                    envelope.seq
                )));
            }
            let (command, position) = envelope.id.rsplit_once('#').ok_or_else(|| {
                StoreError(format!(
                    "line {line}: id {:?} is not <command>#<position>",
                    envelope.id
                ))
            })?;
            let position: usize = position.parse().map_err(|_| {
                StoreError(format!(
                    "line {line}: id {:?} is not <command>#<position>",
                    envelope.id
                ))
            })?;
            if !positions.contains_key(command) && position != 0 {
                return Err(StoreError(format!(
                    "line {line}: command {command:?} must start at position 0"
                )));
            }
            let next = positions.entry(command.to_owned()).or_default();
            // Ids follow the append path: a command's events are contiguous from position 0, in log order.
            if *next != position {
                return Err(StoreError(format!(
                    "line {line}: command {command:?} continues at position {}, got {position}",
                    *next
                )));
            }
            *next += 1;
            if let Some(declared) = event.get("actor_ref").and_then(Value::as_str)
                && envelope.actor_ref.as_deref() != Some(declared)
            {
                return Err(StoreError(format!(
                    "line {line}: actor_ref must come from the payload"
                )));
            }
            envelopes.push(envelope);
        }
        let store = Self::open(path)?;
        // A restore needs a database that holds no history yet, at the current schema version;
        // a read is enough to ask.
        store
            .read(|connection| {
                let version: i64 =
                    connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
                let rows: i64 = connection.query_row(
                    "SELECT (SELECT COUNT(*) FROM events) + (SELECT COUNT(*) FROM commands)",
                    [],
                    |row| row.get(0),
                )?;
                if version != MIGRATIONS.len() as i64 || rows != 0 {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                Ok(())
            })
            .map_err(|error| StoreError(format!("restore needs a fresh database: {error}")))?;
        store.transaction(|tx| {
            let mut by_command = std::collections::BTreeMap::<&str, Vec<&Envelope>>::new();
            for envelope in &envelopes {
                by_command.entry(envelope.id.rsplit_once('#').map_or("", |(command, _)| command)).or_default().push(envelope);
            }
            for (command, batch) in by_command {
                let first = batch[0];
                // A restored command keeps its key and its revision, so a retry still replays it.
                let request = batch.iter().map(|event| json!({ "type": event.event_type, "payload": event.payload })).collect::<Vec<_>>();
                let request_hash = hash_json(&json!({ "stream": first.stream, "expected_rev": first.stream_rev - 1, "events": request }));
                tx.execute(
                    "INSERT INTO commands (id, stream, expected_rev, request_hash, ts_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![command, first.stream, first.stream_rev - 1, request_hash, first.ts_ms],
                )?;
                for envelope in batch {
                    insert_event(tx, envelope, command)?;
                }
            }
            lock_projections(tx)
        })
    }

    /// Arbitrary SQL on the write connection: proves the append-only guards and simulates a failing projection.
    #[doc(hidden)]
    pub fn execute_arbitrary(&self, sql: &str) -> Result<(), StoreError> {
        self.lock()
            .execute_batch(sql)
            .map_err(|error| StoreError(error.to_string()))
    }
}

fn parse_text_json(text: String) -> rusqlite::Result<Value> {
    serde_json::from_str(&text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn connect(path: &str) -> Result<Connection, StoreError> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| StoreError(error.to_string()))?;
    // WAL is a property of the database file; in-memory databases keep their default journal.
    connection
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 30000; PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")
        .map_err(|error| StoreError(error.to_string()))?;
    Ok(connection)
}

/// Validate every event before anything is written: registered type, schema, personal data.
fn validate(index: usize, event: &NewEvent) -> Result<(), AppendError> {
    let spec = event.spec().ok_or_else(|| AppendError::Schema {
        index,
        message: format!("{} is not a registered v1 event type", event.event_type()),
    })?;
    let payload = event
        .payload()
        .as_object()
        .ok_or_else(|| AppendError::Schema {
            index,
            message: "payload must be a JSON object".into(),
        })?;
    (spec.valid)(payload).map_err(|message| AppendError::Schema {
        index,
        message: quote_field(&message),
    })?;
    if let Some(field) = personal_field(payload) {
        return Err(AppendError::Privacy { field });
    }
    Ok(())
}

/// A validator names the offending field; callers get it as an indexable `"field"` path.
fn quote_field(message: &str) -> String {
    match message.split_once(' ') {
        Some((field, rest)) if field.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            format!("\"{field}\" {rest}")
        }
        _ => message.to_owned(),
    }
}

/// The first field path that is personal by name or whose value is an address or phone number.
fn personal_field(payload: &Map<String, Value>) -> Option<String> {
    fn visit(path: &str, name: &str, value: &Value, found: &mut Option<String>) {
        if found.is_some() {
            return;
        }
        let path = if path.is_empty() {
            name.to_owned()
        } else {
            format!("{path}.{name}")
        };
        if !name.is_empty() && personal_name(name) || looks_personal(value) {
            *found = Some(path);
            return;
        }
        match value {
            Value::Object(map) => map
                .iter()
                .for_each(|(name, value)| visit(&path, name, value, found)),
            Value::Array(items) => items.iter().for_each(|item| visit(&path, "", item, found)),
            _ => {}
        }
    }
    let mut found = None;
    payload
        .iter()
        .for_each(|(name, value)| visit("", name, value, &mut found));
    found
}

/// Field names that carry personal data: matched after normalizing case, hyphens and spaces.
fn personal_name(name: &str) -> bool {
    let name = name
        .to_ascii_lowercase()
        .replace(['-', ' ', '.'], "_")
        .replace("_", "");
    const WORDS: [&str; 8] = [
        "email",
        "phone",
        "telephone",
        "mobile",
        "address",
        "contact",
        "fullname",
        "name",
    ];
    WORDS.iter().any(|word| name.contains(word))
}

/// Whether this value is an email address or a phone number, so a caller can refuse input the
/// store's privacy policy would reject before spending a model call on it.
pub fn carries_personal_data(value: &Value) -> bool {
    looks_personal(value)
}

/// A value that is an email address or a phone number, wherever it appears.
fn looks_personal(value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let email = text.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    });
    let phone = text.chars().filter(char::is_ascii_digit).count() >= 10
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || " +-().".contains(c));
    email || phone
}

#[allow(clippy::too_many_arguments)]
fn append_command(
    tx: &Connection,
    stream: &str,
    expected: i64,
    declared: Option<i64>,
    events: &[NewEvent],
    idem_key: &str,
    request_hash: &str,
    actor_ref: Option<&str>,
    ts_ms: i64,
) -> rusqlite::Result<Result<Vec<Envelope>, AppendError>> {
    if let Some(stored) = tx
        .query_row(
            "SELECT request_hash FROM commands WHERE id = ?1",
            [idem_key],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        let outcome = if stored == request_hash {
            AppendError::Replayed(read_events(tx, Some(idem_key), None, None)?)
        } else {
            AppendError::IdempotencyConflict {
                key: idem_key.into(),
            }
        };
        return Ok(Err(outcome));
    }
    // An observation is immutable: a claim id may be written once, ever, including inside one batch.
    let mut observed = std::collections::BTreeSet::new();
    for (index, event) in events.iter().enumerate() {
        if event.event_type() != "claim_observed" {
            continue;
        }
        let Some(claim_id) = event.payload().get("claim_id").and_then(Value::as_str) else {
            continue;
        };
        let stored: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM claims WHERE claim_id = ?1)",
            [claim_id],
            |row| row.get(0),
        )?;
        if stored || !observed.insert(claim_id.to_owned()) {
            return Ok(Err(AppendError::Schema {
                index,
                message: format!(
                    "\"claim_id\" {claim_id:?} is already observed; observations are immutable"
                ),
            }));
        }
    }
    let actual = stream_rev(tx, stream)?;
    if actual != expected {
        return Ok(Err(AppendError::Conflict {
            expected: declared,
            actual,
        }));
    }
    tx.execute("INSERT INTO commands (id, stream, expected_rev, request_hash, ts_ms) VALUES (?1, ?2, ?3, ?4, ?5)", params![idem_key, stream, expected, request_hash, ts_ms])?;
    let first_seq = tx.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM events", [], |row| {
        row.get::<_, i64>(0)
    })?;
    let mut written = Vec::with_capacity(events.len());
    for (index, event) in events.iter().enumerate() {
        let envelope = Envelope {
            seq: first_seq + index as i64,
            // Identity derives from the command and position, so restore and replay keep the same references.
            id: EventStore::event_id(idem_key, index),
            event_type: event.event_type().into(),
            schema_version: event.spec().map_or(1, |spec| spec.schema_version),
            ts_ms,
            actor_ref: event
                .payload()
                .get("actor_ref")
                .and_then(Value::as_str)
                .map(str::to_owned),
            stream: stream.into(),
            stream_rev: expected + 1 + index as i64,
            payload: event.payload().clone(),
        };
        insert_event(tx, &envelope, idem_key)?;
        written.push(envelope);
    }
    lock_projections(tx)?;
    if let Some(actor_ref) = actor_ref {
        // Private data never enters an event: a detachable, redactable identity row.
        tx.execute(
            "INSERT OR IGNORE INTO private_identities (actor_ref, display_name) VALUES (?1, ?1)",
            [actor_ref],
        )?;
    }
    Ok(Ok(written))
}

fn insert_event(
    connection: &Connection,
    envelope: &Envelope,
    cmd_id: &str,
) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO events (seq, id, cmd_id, type, schema_version, ts_ms, actor_ref, stream, stream_rev, payload) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![envelope.seq, envelope.id, cmd_id, envelope.event_type, envelope.schema_version, envelope.ts_ms, envelope.actor_ref, envelope.stream, envelope.stream_rev, envelope.payload.to_string()],
    )?;
    Ok(())
}

impl EventStore {
    /// Whether a stream already processed exactly this content, so the work is a no-op.
    pub fn content_processed(&self, stream: &str, content_hash: &str) -> Result<bool, StoreError> {
        self.read(|connection| {
            connection.query_row(
                "SELECT EXISTS (SELECT 1 FROM content_markers WHERE stream = ?1 AND content_hash = ?2)",
                params![stream, content_hash],
                |row| row.get(0),
            )
        })
    }
}

fn stream_rev(connection: &Connection, stream: &str) -> rusqlite::Result<i64> {
    connection.query_row(
        "SELECT COALESCE(MAX(stream_rev), 0) FROM events WHERE stream = ?1",
        [stream],
        |row| row.get(0),
    )
}

/// Claims that back a selected assertion: the assertion row names its claim.
fn count_selected_claims(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row(
        "SELECT COUNT(*) FROM claims c JOIN assertions a ON a.claim_id = c.claim_id",
        [],
        |row| row.get(0),
    )
}

fn read_events(
    connection: &Connection,
    cmd_id: Option<&str>,
    since: Option<i64>,
    watermark: Option<i64>,
) -> rusqlite::Result<Vec<Envelope>> {
    let mut statement = connection.prepare(
        "SELECT seq, id, type, schema_version, ts_ms, actor_ref, stream, stream_rev, payload FROM events \
         WHERE (?1 IS NULL OR cmd_id = ?1) AND (?2 IS NULL OR seq > ?2) AND (?3 IS NULL OR seq <= ?3) ORDER BY seq",
    )?;
    statement
        .query_map(params![cmd_id, since, watermark], |row| {
            let text = row.get::<_, String>(8)?;
            Ok(Envelope {
                seq: row.get(0)?,
                id: row.get(1)?,
                event_type: row.get(2)?,
                schema_version: row.get(3)?,
                ts_ms: row.get(4)?,
                actor_ref: row.get(5)?,
                stream: row.get(6)?,
                stream_rev: row.get(7)?,
                payload: parse_text_json(text)?,
            })
        })?
        .collect()
}

/// Make the projection tables equal the fold of every stored event up to the current watermark.
/// One effect per event type: appends, restores and rebuilds all end in this function.
fn lock_projections(connection: &Connection) -> rusqlite::Result<()> {
    let mut fold = Fold::default();
    for event in read_events(connection, None, None, None)? {
        fold.apply(&event);
    }
    for statement in [
        "DELETE FROM claims",
        "DELETE FROM assertions",
        "DELETE FROM dependencies",
    ] {
        connection.execute(statement, [])?;
    }
    for (claim_id, claim) in &fold.claims {
        connection.execute(
            "INSERT INTO claims (claim_id, subject, predicate, value, unit, qualifiers, seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                claim_id,
                claim["subject"].as_str(),
                claim["predicate"].as_str(),
                claim["value"].to_string(),
                claim["unit"].as_str(),
                claim["qualifiers"].to_string(),
                claim["seq"].as_i64()
            ],
        )?;
    }
    for (key, assertion) in &fold.assertions {
        connection.execute(
            "INSERT INTO assertions (assertion_key, claim_id, state, value, qualifiers, set_at_seq) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                key,
                assertion["claim_id"].as_str(),
                assertion["state"].as_str(),
                assertion["value"].to_string(),
                assertion["qualifiers"].to_string(),
                assertion["seq"].as_i64()
            ],
        )?;
    }
    for (guide, entry) in &fold.dependencies {
        for (list, kind) in [("claims", "claim"), ("predicates", "predicate")] {
            for key in entry[list].as_array().into_iter().flatten() {
                connection.execute(
                    "INSERT OR IGNORE INTO dependencies (guide_id, kind, key) VALUES (?1, ?2, ?3)",
                    params![guide, kind, key.as_str()],
                )?;
            }
        }
    }
    Ok(())
}

/// Fold the online projection tables into the same shape `replay_to` folds from events.
/// The contribution ledger is derived from the log, so both sides fold the same events.
fn fold_from_tables(connection: &Connection) -> rusqlite::Result<Fold> {
    let mut fold = Fold::default();
    for event in read_events(connection, None, None, None)? {
        if matches!(
            event.event_type.as_str(),
            "points_awarded" | "points_revoked"
        ) {
            fold.apply(&event);
        }
    }
    let mut claims = connection
        .prepare("SELECT claim_id, subject, predicate, value, unit, qualifiers FROM claims")?;
    for row in claims.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, String>(5)?,
        ))
    })? {
        let (claim_id, subject, predicate, value, unit, qualifiers) = row?;
        // Stored as JSON text; parsing it back keeps the row and the fold identical.
        let value = parse_text_json(value)?;
        let qualifiers = parse_text_json(qualifiers)?;
        fold.claims.insert(
            claim_id,
            json!({ "subject": subject, "predicate": predicate, "value": value, "unit": unit, "qualifiers": qualifiers }),
        );
    }
    let mut assertions =
        connection.prepare("SELECT assertion_key, claim_id, value, qualifiers FROM assertions")?;
    for row in assertions.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
        ))
    })? {
        let (key, claim_id, value, qualifiers) = row?;
        // Selection state is a status input on the row, outside the hash; the hash holds what was selected.
        fold.assertions.insert(key, json!({ "claim_id": claim_id, "value": parse_text_json(value)?, "qualifiers": parse_text_json(qualifiers)? }));
    }
    let mut dependencies = connection.prepare("SELECT guide_id, kind, key FROM dependencies")?;
    for row in dependencies.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })? {
        let (guide, kind, key) = row?;
        let list = if kind == "claim" {
            "claims"
        } else {
            "predicates"
        };
        fold.dependencies
            .entry(guide)
            .or_insert_with(|| json!({ "claims": [], "predicates": [] }))[list]
            .as_array_mut()
            .unwrap()
            .push(Value::String(key));
    }
    Ok(fold)
}

/// The store's writer held by a test: appends run under the same lock a normal append takes.
pub struct WriterHold<'a> {
    store: &'a EventStore,
    guard: MutexGuard<'a, Connection>,
}

impl WriterHold<'_> {
    /// Simulate work under the lock, so other writers demonstrably queue behind it.
    pub fn hold_for(&self, duration: std::time::Duration) {
        std::thread::sleep(duration);
    }

    pub fn append(
        &mut self,
        stream: &str,
        expected: Option<i64>,
        events: Vec<NewEvent>,
        idem_key: &str,
    ) -> Result<Vec<Envelope>, AppendError> {
        let ts_ms = self.store.clock.now_ms();
        EventStore::append_locked(
            &mut self.guard,
            stream,
            expected.unwrap_or(0),
            expected,
            &events,
            idem_key,
            ts_ms,
        )
    }
}
