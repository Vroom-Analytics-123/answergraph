//! Atomic worst-case reservations, settlement, uncertain billing and the private trace ledger.
//!
//! One SQLite file (the git-ignored `data/trace.db`) holds both the operational ledger and the
//! raw trace. Every decision happens in one immediate transaction, so concurrent processes
//! serialise on SQLite's write lock and can never reserve the same remaining dollars.
//!
//! shortcut: the full check-and-reserve path runs under one in-process mutex; that is enough for
//! the single Axum process plus its provider worker. Upgrade to per-path ledgers if a second writer
//! process is introduced.

use crate::ember_cost::Pricing;
use crate::money::Micros;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The whole hackathon allowance across every bucket, including experiments.
pub const TOTAL_CAP: &str = "10.00";
/// The guide-building envelope inside the total cap.
pub const GUIDE_CAP: &str = "7.00";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS reservations (
  share       TEXT PRIMARY KEY,
  call_id     TEXT NOT NULL,
  attempt     INTEGER NOT NULL,
  purpose     TEXT NOT NULL,
  bucket      TEXT NOT NULL,
  worst_case  INTEGER NOT NULL,
  input_bound INTEGER NOT NULL,
  max_output  INTEGER NOT NULL,
  state       TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS attempts (
  id            INTEGER PRIMARY KEY,
  call_id       TEXT NOT NULL,
  trace_id      TEXT NOT NULL,
  share         TEXT,
  purpose       TEXT NOT NULL,
  bucket        TEXT NOT NULL,
  started_at    INTEGER NOT NULL,
  finished_at   INTEGER,
  outcome       TEXT NOT NULL,
  input_tokens  INTEGER,
  cached_tokens INTEGER,
  output_tokens INTEGER,
  cost          INTEGER
);
CREATE TABLE IF NOT EXISTS calls (
  call_id     TEXT PRIMARY KEY,
  fingerprint TEXT NOT NULL UNIQUE,
  result_json TEXT,
  output_json TEXT
);
CREATE TABLE IF NOT EXISTS circuit_state (
  id        INTEGER PRIMARY KEY CHECK (id = 1),
  failures  INTEGER NOT NULL,
  last_fail INTEGER NOT NULL
);
INSERT OR IGNORE INTO circuit_state (id, failures, last_fail) VALUES (1, 0, 0);
CREATE TABLE IF NOT EXISTS debug_log (id INTEGER PRIMARY KEY, line TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS adjustments (
  id     INTEGER PRIMARY KEY,
  amount INTEGER NOT NULL,
  note   TEXT NOT NULL,
  ts     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS attempts_by_call ON attempts (call_id, id);
";

const OPEN_RESERVATIONS: &str = "'reserved','uncertain'";

/// The circuit-breaker policy: failed attempts inside this many seconds count as recent.
const CIRCUIT_RESET_SECONDS: u64 = 60;

/// The hackathon ceiling: the `$10` total and the `$7` guide envelope inside it.
#[derive(Clone, Debug)]
pub struct Caps {
    total: Micros,
    guide: Micros,
}

impl Caps {
    pub fn new(total: &str, guide: &str) -> Option<Self> {
        Some(Self {
            total: Micros::parse(total)?,
            guide: Micros::parse(guide)?,
        })
    }

    /// The published caps. Reserved from the defaults whatever the credential provides it.
    pub fn published() -> Self {
        Self::new(TOTAL_CAP, GUIDE_CAP).expect("published caps parse")
    }

    pub fn total(&self) -> Micros {
        self.total
    }

    pub fn guide(&self) -> Micros {
        self.guide
    }
}

impl Default for Caps {
    fn default() -> Self {
        Self::published()
    }
}

/// Why a request was refused before transport. Refusals spend nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Cap {
        bucket: String,
        cap: Micros,
        committed: Micros,
        worst_case: Micros,
    },
    ContextWindow {
        input_bound: u64,
        limit: u64,
    },
    LedgerUnavailable,
}

/// A reserved share of the budget for exactly one network attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservation {
    pub share: String,
    pub call_id: String,
    pub attempt: u32,
    pub worst_case: Micros,
    pub input_bound: u64,
    pub max_output_tokens: u64,
    pub bucket: String,
}

/// Token usage reported by the provider. Reasoning tokens are already inside `output_tokens`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

/// One trace row: a network attempt, or a local refusal with no network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub call_id: String,
    pub trace_id: String,
    pub purpose: String,
    pub bucket: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub outcome: String,
    pub usage: Option<Usage>,
    pub cost: Option<Micros>,
    pub uncertain_since: Option<u64>,
    pub network_attempts: u32,
}

/// Settled, outstanding and prior spend, per bucket.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    spent: Micros,
    reserved: Micros,
    prior: Micros,
    by_bucket: BTreeMap<String, Micros>,
}

impl Totals {
    pub fn spent(&self) -> Micros {
        self.spent
    }

    /// Outstanding reservations, including uncertain ones, so a worst case is never free.
    pub fn reserved(&self) -> Micros {
        self.reserved
    }

    pub fn prior(&self) -> Micros {
        self.prior
    }

    pub fn by_bucket(&self, bucket: &str) -> Micros {
        self.by_bucket.get(bucket).copied().unwrap_or(Micros::ZERO)
    }

    /// Settled plus outstanding reservations plus reconciled prior spend.
    pub fn committed(&self) -> Micros {
        self.spent + self.reserved + self.prior
    }

    pub fn remaining(&self, cap: &str) -> Option<Micros> {
        Some(Micros::parse(cap)?.saturating_sub(self.committed()))
    }
}

type Clock = Box<dyn Fn() -> u64 + Send + Sync>;

/// An open trace ledger. Share it with `Arc` from every worker that may call the provider.
pub struct Ledger {
    connection: Mutex<Connection>,
    clock: Mutex<Clock>,
    sequence: AtomicU64,
    directory: PathBuf,
}

impl Ledger {
    /// Opens the private trace database at `path`, creating it and its directory if needed.
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let directory = path
            .as_ref()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        std::fs::create_dir_all(&directory)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(10))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.execute_batch(SCHEMA)?;
        Ok(Self {
            connection: Mutex::new(connection),
            clock: Mutex::new(Box::new(wall_clock)),
            sequence: AtomicU64::new(1),
            directory,
        })
    }

    /// Replaces the clock; tests inject one, the app keeps the wall clock.
    pub fn set_clock(&self, clock: impl Fn() -> u64 + Send + Sync + 'static) {
        *self.clock.lock().unwrap() = Box::new(clock);
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Binds a client's clock to this ledger's clock, so a reset needs no sleeping. Ledgers opened
    /// later on the same directory (a fresh client in a test) follow the most recent binding.
    pub fn bind_clock(&self, target: &Mutex<Box<dyn Fn() -> u64 + Send + Sync>>) {
        let current = std::mem::replace(&mut *self.clock.lock().unwrap(), Box::new(wall_clock));
        *target.lock().unwrap() = current;
    }

    fn now(&self) -> u64 {
        (self.clock.lock().unwrap())()
    }

    pub(crate) fn with<T>(
        &self,
        action: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let mut connection = self.connection.lock().unwrap();
        action(&mut connection)
    }

    /// Reserves the worst case atomically, or refuses. The check and the insert share one
    /// immediate transaction, so concurrent callers cannot reserve the same remaining budget.
    pub fn reserve(
        &self,
        purpose: &str,
        bucket: &str,
        input_bound: u64,
        max_output_tokens: u64,
        pricing: &Pricing,
        caps: &Caps,
    ) -> Result<Reservation, Refusal> {
        if input_bound > Pricing::MAX_INPUT_TOKENS {
            return Err(Refusal::ContextWindow {
                input_bound,
                limit: Pricing::MAX_INPUT_TOKENS,
            });
        }
        let worst_case = pricing.worst_case(input_bound, max_output_tokens);
        // Anything that builds guide evidence is bounded by the $7 envelope as well as by $10.
        let ceiling = match bucket == "guide" || purpose == "extraction" {
            true => caps.total.min(caps.guide),
            false => caps.total,
        };
        let failure = |committed| Refusal::Cap {
            bucket: bucket.to_owned(),
            cap: ceiling,
            committed,
            worst_case,
        };
        let outcome = self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let totals = read_totals(&transaction)?;
            if totals.committed() + worst_case > ceiling {
                return Ok(Err(failure(totals.committed())));
            }
            let share = self.next_share();
            transaction.execute(
                "INSERT INTO reservations (share, call_id, attempt, purpose, bucket, worst_case, input_bound, max_output, state)
                 VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, 'reserved')",
                params![share, share, purpose, bucket, worst_case.micros(), input_bound as i64, max_output_tokens as i64],
            )?;
            transaction.commit()?;
            Ok(Ok(Reservation {
                call_id: share.clone(),
                share,
                attempt: 1,
                worst_case,
                input_bound,
                max_output_tokens,
                bucket: bucket.to_owned(),
            }))
        });
        outcome.unwrap_or(Err(Refusal::LedgerUnavailable))
    }

    /// Reserves a retry separately in the same call. A call is capped at two network attempts.
    pub fn reserve_retry(
        &self,
        first: &Reservation,
        pricing: &Pricing,
        caps: &Caps,
    ) -> Option<Reservation> {
        if self.network_attempts(&first.call_id) >= 2 {
            return None;
        }
        let retry = self
            .reserve(
                &first.bucket,
                &first.bucket,
                first.input_bound,
                first.max_output_tokens,
                pricing,
                caps,
            )
            .ok()?;
        self.with(|connection| {
            connection.execute(
                "UPDATE reservations SET call_id = ?1, attempt = 2 WHERE share = ?2",
                params![first.call_id, retry.share],
            )?;
            Ok(())
        })
        .ok()?;
        Some(Reservation {
            call_id: first.call_id.clone(),
            attempt: 2,
            ..retry
        })
    }

    /// Records one failed attempt; it also counts toward the circuit. `finish` does the same in
    /// the attempt's own transaction; a refusal or a guard refusal is not a provider failure and
    /// never opens the circuit.
    pub fn record_failure(&self, now: u64) {
        let _ = self.with(|connection| {
            connection.execute(
                "UPDATE circuit_state SET failures = failures + 1, last_fail = ?1 WHERE id = 1",
                params![now as i64],
            )?;
            Ok(())
        });
    }

    /// Records a local refusal (spend guard or circuit): traced, no reservation, no network, and
    /// no effect on the circuit counter.
    pub fn refused(&self, call_id: &str, purpose: &str, bucket: &str) -> String {
        let trace_id = format!(
            "trc-{:08x}-{:06x}",
            std::process::id(),
            self.sequence.fetch_add(1, Ordering::SeqCst)
        );
        let now = self.now() as i64;
        self.with(|connection| {
            connection.execute(
                "INSERT INTO attempts (call_id, trace_id, share, purpose, bucket, started_at, finished_at, outcome)
                 VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?5, 'refused')",
                params![call_id, trace_id, purpose, bucket, now],
            )?;
            Ok(())
        })
        .ok();
        trace_id
    }

    /// A success clears the window: only consecutive failures open the circuit.
    pub fn record_success(&self) {
        let _ = self.with(|connection| {
            connection.execute("UPDATE circuit_state SET failures = 0 WHERE id = 1", [])?;
            Ok(())
        });
    }

    /// Records one trace attempt and its effect on the circuit in one transaction.
    pub fn begin(&self, reservation: &Reservation, purpose: &str) -> String {
        let trace_id = format!(
            "trc-{:08x}-{:06x}",
            std::process::id(),
            self.sequence.fetch_add(1, Ordering::SeqCst)
        );
        let now = self.now() as i64;
        let _ = self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            transaction.execute(
                "INSERT INTO attempts (call_id, trace_id, share, purpose, bucket, started_at, outcome)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'in_flight')",
                params![reservation.call_id, trace_id, reservation.share, purpose, reservation.bucket, now],
            )?;
            transaction.commit()?;
            Ok(())
        });
        trace_id
    }

    /// Finishes an attempt and adjusts the circuit counter atomically with it.
    pub fn finish(&self, trace_id: &str, outcome: &str, usage: Option<Usage>, pricing: &Pricing) {
        let cost = usage.map(|usage| {
            pricing.cost(
                usage.input_tokens,
                usage.cached_input_tokens,
                usage.output_tokens,
            )
        });
        let now = self.now() as i64;
        let state = match outcome {
            "timeout" => "uncertain",
            _ => "settled",
        };
        let _ = self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            transaction.execute(
                "UPDATE attempts SET finished_at = ?1, outcome = ?2, input_tokens = ?3, cached_tokens = ?4, output_tokens = ?5, cost = ?6
                 WHERE trace_id = ?7",
                params![
                    now,
                    outcome,
                    usage.map(|usage| usage.input_tokens as i64),
                    usage.map(|usage| usage.cached_input_tokens as i64),
                    usage.map(|usage| usage.output_tokens as i64),
                    cost.map(|cost| cost.micros()),
                    trace_id
                ],
            )?;
            transaction.execute(
                "UPDATE reservations SET state = ?1 WHERE share = (SELECT share FROM attempts WHERE trace_id = ?2)",
                params![state, trace_id],
            )?;
            match outcome {
                "ok" => {
                    transaction.execute("UPDATE circuit_state SET failures = 0 WHERE id = 1", [])?;
                }
                "timeout" | "unavailable" | "malformed" | "error" => {
                    transaction.execute(
                        "UPDATE circuit_state SET failures = failures + 1, last_fail = ?1 WHERE id = 1",
                        params![now],
                    )?;
                }
                _ => {}
            }
            transaction.commit()?;
            Ok(())
        });
    }

    /// The ledger's clock as a UNIX second.
    pub fn now_second(&self) -> u64 {
        self.now()
    }

    /// True while four or more consecutive failures happened within the reset window.
    pub fn circuit_open(&self) -> bool {
        self.circuit_open_at(self.now())
    }

    /// The circuit's open state at an explicit instant, read from the stored counter.
    pub fn circuit_open_at(&self, now: u64) -> bool {
        let state: Option<(u64, u64)> = self
            .with(|connection| {
                connection
                    .query_row(
                        "SELECT failures, last_fail FROM circuit_state WHERE id = 1",
                        [],
                        |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64)),
                    )
                    .optional()
            })
            .ok()
            .flatten();
        match state {
            Some((failures, last_fail)) => breaker_open(failures, last_fail, now),
            None => false,
        }
    }

    /// Spend from before a client began, reconciled against the provider dashboard. It reduces
    /// the remaining budget, is never attributed to a bucket, and stays out of the export.
    pub fn prior_spend(&self, amount: &str, note: &str) -> Option<()> {
        let amount = Micros::parse(amount)?;
        self.with(|connection| {
            connection.execute(
                "INSERT INTO adjustments (amount, note, ts) VALUES (?1, ?2, ?3)",
                params![amount.micros(), note, self.now() as i64],
            )?;
            Ok(())
        })
        .ok()?;
        Some(())
    }

    pub fn totals(&self) -> Totals {
        self.with(|connection| read_totals(connection))
            .unwrap_or_default()
    }

    /// A call's stored result: request fingerprint and result JSON.
    pub fn call(&self, call_id: &str) -> rusqlite::Result<Option<(String, Option<String>)>> {
        self.with(|connection| {
            connection
                .query_row(
                    "SELECT fingerprint, result_json FROM calls WHERE call_id = ?1",
                    params![call_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
        })
    }

    /// Finds a call by the fingerprint of its exact request, so a retried command replays.
    pub fn call_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> rusqlite::Result<Option<(String, Option<String>)>> {
        self.with(|connection| {
            connection
                .query_row(
                    "SELECT call_id, result_json FROM calls WHERE fingerprint = ?1",
                    params![fingerprint],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
        })
    }

    pub fn remember(
        &self,
        call_id: &str,
        fingerprint: &str,
        result_json: &str,
    ) -> rusqlite::Result<()> {
        self.with(|connection| {
            connection.execute(
                "INSERT INTO calls (call_id, fingerprint, result_json) VALUES (?1, ?2, ?3)
                 ON CONFLICT(call_id) DO UPDATE SET result_json = excluded.result_json",
                params![call_id, fingerprint, result_json],
            )?;
            Ok(())
        })
    }

    /// The provider-reported usage of a traced attempt.
    pub fn usage_of(&self, trace_id: &str) -> rusqlite::Result<Option<Usage>> {
        self.with(|connection| {
            connection
                .query_row(
                    "SELECT input_tokens, cached_tokens, output_tokens FROM attempts WHERE trace_id = ?1",
                    params![trace_id],
                    |row| {
                        let input = row.get::<_, Option<i64>>(0)?;
                        Ok(input.map(|input_tokens| Usage {
                            input_tokens: input_tokens as u64,
                            cached_input_tokens: row.get::<_, Option<i64>>(1).unwrap_or(None).unwrap_or(0) as u64,
                            output_tokens: row.get::<_, Option<i64>>(2).unwrap_or(None).unwrap_or(0) as u64,
                        }))
                    },
                )
                .optional()
                .map(Option::flatten)
        })
    }

    /// How many attempts of this call reached the network.
    pub fn network_attempts(&self, call_id: &str) -> u32 {
        let count = self.with(|connection| {
            let count: u32 = connection.query_row(
                "SELECT COUNT(*) FROM attempts WHERE call_id = ?1 AND share IS NOT NULL",
                params![call_id],
                |row| row.get(0),
            )?;
            Ok(count)
        });
        count.unwrap_or(0)
    }

    /// Every trace row in start order.
    pub fn rows(&self) -> rusqlite::Result<Vec<Attempt>> {
        self.with(|connection| {
            let mut statement = connection.prepare(
                "SELECT a.call_id, a.trace_id, a.purpose, a.bucket, a.started_at, a.finished_at, a.outcome,
                        a.input_tokens, a.cached_tokens, a.output_tokens, a.cost, r.state, a.share
                 FROM attempts a LEFT JOIN reservations r ON r.share = a.share ORDER BY a.id",
            )?;
            let rows = statement.query_map([], |row| {
                let usage = match row.get::<_, Option<i64>>(7)? {
                    Some(input_tokens) => Some(Usage {
                        input_tokens: input_tokens as u64,
                        cached_input_tokens: row.get::<_, Option<i64>>(8)?.unwrap_or(0) as u64,
                        output_tokens: row.get::<_, Option<i64>>(9)?.unwrap_or(0) as u64,
                    }),
                    None => None,
                };
                let outcome: String = row.get(6)?;
                let reservation_state: Option<String> = row.get(11)?;
                let started_at = row.get::<_, i64>(4).map(|value| value as u64)?;
                let uncertain = outcome == "timeout" || reservation_state.as_deref() == Some("uncertain");
                Ok(Attempt {
                    call_id: row.get(0)?,
                    trace_id: row.get(1)?,
                    purpose: row.get(2)?,
                    bucket: row.get(3)?,
                    started_at,
                    finished_at: row.get::<_, Option<i64>>(5)?.map(|value| value as u64),
                    uncertain_since: uncertain.then_some(started_at),
                    outcome,
                    usage,
                    cost: row.get::<_, Option<i64>>(10)?.map(Micros::from_micros),
                    network_attempts: u32::from(row.get::<_, Option<String>>(12)?.is_some()),
                })
            })?;
            rows.collect()
        })
    }

    /// The sanitized export: real usage and trace linkage, no prompt, document or completion text.
    /// One JSON object per network attempt, deterministic order, with explicitly marked redaction.
    pub fn export_jsonl(&self) -> rusqlite::Result<String> {
        let mut out = String::new();
        for row in self.rows()?.iter().filter(|row| row.network_attempts > 0) {
            let usage = row.usage.unwrap_or_default();
            let cost = row
                .cost
                .map_or_else(|| "unknown".to_owned(), |cost| cost.to_string());
            let item = serde_json::json!({
                "call_id": row.call_id,
                "trace_id": row.trace_id,
                "purpose": row.purpose,
                "bucket": row.bucket,
                "started_at": row.started_at,
                "outcome": row.outcome,
                "input_tokens": usage.input_tokens,
                "cached_input_tokens": usage.cached_input_tokens,
                "output_tokens": usage.output_tokens,
                "cost_usd": cost,
                "redacted": true,
            });
            out.push_str(&item.to_string());
            out.push('\n');
        }
        Ok(out)
    }

    /// A primary key unique across threads and process restarts. The reservation insert is the
    /// authority on uniqueness: a colliding share would fail the whole transaction, never deduct.
    fn next_share(&self) -> String {
        let nonce: u64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.subsec_nanos() as u64);
        format!(
            "s{:08x}{:08x}{:06x}",
            std::process::id(),
            nonce,
            self.sequence.fetch_add(1, Ordering::SeqCst)
        )
    }
}

/// Whether a recorded failure at `at` (UNIX seconds) is inside the reset window ending at `now`.
/// A failure from the future (clock replayed, injected clock changed) is stale, not recent.
/// The circuit-breaker policy: 4 consecutive failed attempts inside 60 s open the circuit, and a
/// probe is allowed once 60 s have passed since the most recent failure. A failure recorded after
/// `now` (a clock replayed to an earlier instant) is stale, never recent.
/// The circuit policy: four consecutive failures open it, and the probe is allowed once the most
/// recent failure is older than the reset window. A failure stamped after `now` (a replayed
/// clock) is stale, never recent.
fn breaker_open(failures: u64, last_fail: u64, now: u64) -> bool {
    if failures < 4 {
        return false;
    }
    let age = match now.checked_sub(last_fail) {
        Some(age) => age,
        None => return false,
    };
    age <= CIRCUIT_RESET_SECONDS
}

fn wall_clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn read_totals(connection: &Connection) -> rusqlite::Result<Totals> {
    let mut totals = Totals::default();
    let mut statement = connection.prepare(
        "SELECT bucket, COALESCE(cost, 0) FROM attempts WHERE outcome IN ('ok', 'malformed')",
    )?;
    for row in statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })? {
        let (bucket, cost) = row?;
        totals.spent += Micros::from_micros(cost);
        *totals.by_bucket.entry(bucket).or_insert(Micros::ZERO) += Micros::from_micros(cost);
    }
    let outstanding: i64 = connection.query_row(
        &format!("SELECT COALESCE(SUM(worst_case), 0) FROM reservations WHERE state IN ({OPEN_RESERVATIONS})"),
        [],
        |row| row.get(0),
    )?;
    totals.reserved = Micros::from_micros(outstanding);
    let prior: i64 = connection.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM adjustments",
        [],
        |row| row.get(0),
    )?;
    totals.prior = Micros::from_micros(prior);
    Ok(totals)
}
/// Diagnostics for the trace database: per-table row counts (no text).
pub fn row_counts(ledger: &Ledger) -> rusqlite::Result<Vec<(String, i64)>> {
    ledger.with(|connection| {
        let mut counts = Vec::new();
        for table in ["reservations", "attempts", "calls", "adjustments"] {
            let count: i64 =
                connection.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })?;
            counts.push((table.to_owned(), count));
        }
        let mode: String = connection.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        counts.push((format!("journal={mode}"), 0));
        Ok(counts)
    })
}

/// The breaker policy: a call is refused while the last few attempts all failed recently.
#[cfg(test)]
mod breaker_state_tests {
    use super::{CIRCUIT_RESET_SECONDS, breaker_open};

    #[test]
    fn three_failed_attempts_never_open_a_fourth_stays_open_and_the_window_closes_it() {
        let now = 1_767_000_000u64;
        for count in 1..=3u64 {
            assert!(!breaker_open(count, now, now), "after {count} attempts");
        }
        assert!(
            breaker_open(4, now, now),
            "the fourth consecutive failure opens it"
        );
        assert!(
            breaker_open(4, now, now + CIRCUIT_RESET_SECONDS),
            "still open at the bound"
        );
        assert!(
            !breaker_open(4, now, now + CIRCUIT_RESET_SECONDS + 1),
            "closed after the bound"
        );
        assert!(breaker_open(9, now, now + 1), "a long streak stays open");
    }

    #[test]
    fn a_failure_stamped_after_the_reading_instant_is_a_replayed_clock_not_a_recent_failure() {
        let now = 1_767_000_000u64;
        assert!(!breaker_open(6, now + 5, now));
    }
}
