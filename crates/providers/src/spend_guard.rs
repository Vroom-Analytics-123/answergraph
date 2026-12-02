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
/// Exact dollar amounts, so a caller can state and compare a cap without floats.
pub use crate::money::Micros;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The default whole hackathon allowance across every bucket, including experiments.
pub const TOTAL_CAP: &str = "10.00";
/// The default guide-building envelope inside the total cap.
pub const GUIDE_CAP: &str = "7.00";
/// The largest total the hosted app may publish. The default stays `$10`; a hosted deployment
/// must opt in explicitly and can raise it to this bound.
pub const HOSTED_TOTAL_CAP_MAX: &str = "25.00";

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
CREATE TABLE IF NOT EXISTS trace_ids (
  id INTEGER PRIMARY KEY AUTOINCREMENT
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
  attempt       INTEGER NOT NULL DEFAULT 1,
  input_tokens  INTEGER,
  cached_tokens INTEGER,
  output_tokens INTEGER,
  cost          INTEGER
);
CREATE TABLE IF NOT EXISTS dedupe (
  call_id      TEXT PRIMARY KEY,
  fingerprint  TEXT NOT NULL UNIQUE,
  result_json  TEXT,
  trace_id     TEXT
);
-- Ownership is a durable state, never inferred from the absence of a reservation:
-- 'started' until it ends: 'finished' with a stored result, 'refused' terminally, or
-- 'unreplayable' when a real result could not be stored (so it is never silently re-sent).
CREATE TABLE IF NOT EXISTS calls (
  call_id  TEXT PRIMARY KEY,
  state    TEXT NOT NULL CHECK (state IN ('started', 'finished', 'refused', 'unreplayable'))
);
CREATE TABLE IF NOT EXISTS circuit_state (
  id        INTEGER PRIMARY KEY CHECK (id = 1),
  failures  INTEGER NOT NULL,
  last_fail INTEGER NOT NULL
);
INSERT OR IGNORE INTO circuit_state (id, failures, last_fail) VALUES (1, 0, 0);
CREATE TABLE IF NOT EXISTS adjustments (
  id     INTEGER PRIMARY KEY,
  amount INTEGER NOT NULL,
  note   TEXT NOT NULL,
  ts     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS attempts_by_call ON attempts (call_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS attempts_trace_id_unique ON attempts (trace_id);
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

    /// The default published caps: `$10` total and the `$7` guide envelope inside it.
    pub fn published() -> Self {
        Self::new(TOTAL_CAP, GUIDE_CAP).expect("published caps parse")
    }

    /// An explicit hosted allowance. The total must stay at or below [`HOSTED_TOTAL_CAP_MAX`]
    /// and the guide envelope must fit inside the total, so the advertised total is reachable.
    pub fn hosted(total: &str, guide: &str) -> Option<Self> {
        let caps = Self::new(total, guide)?;
        let max = Micros::parse(HOSTED_TOTAL_CAP_MAX)?;
        (caps.total <= max && caps.guide <= caps.total).then_some(caps)
    }

    /// A request's own tighter ceiling inside the published caps: whichever is lower. A request
    /// can never widen the published total or its guide envelope, it can only spend less.
    pub fn tighten(total: &str, guide: &str) -> Option<Self> {
        Self::tighten_within(&Self::published(), total, guide)
    }

    /// The same tightening against an explicit published allowance, so a hosted process validates
    /// its request ceiling against its own published caps instead of the `$10` default.
    pub fn tighten_within(published: &Caps, total: &str, guide: &str) -> Option<Self> {
        let requested = Self::new(total, guide)?;
        Some(Self {
            total: requested.total.min(published.total),
            guide: requested.guide.min(published.guide),
        })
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
    RetryExhausted,
}

/// What the ledger knows about one exact request, decided atomically.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// This caller won the call and may reserve and trace it under this id.
    Started { call_id: String },
    /// The identical call is being sent right now by another caller.
    InFlight(String),
    /// The identical call already ended. `result` is present only for a validated success; a
    /// refusal or error is never a cached answer. `state` lets the caller distinguish a failed
    /// call (retryable) from a result it already delivered but could not store (`unreplayable`).
    Finished {
        call_id: String,
        result: Option<String>,
        trace_id: Option<String>,
        state: String,
    },
}

/// One attempt's reservation after the non-transactional checks: its worst case and the ceiling
/// that bounds it. Guide evidence is bounded by the `$7` envelope as well as by `$10`.
struct ReservationRequest<'a> {
    purpose: &'a str,
    bucket: &'a str,
    input_bound: u64,
    max_output_tokens: u64,
    worst_case: Micros,
    ceiling: Micros,
}

impl<'a> ReservationRequest<'a> {
    fn checked(
        purpose: &'a str,
        bucket: &'a str,
        input_bound: u64,
        max_output_tokens: u64,
        pricing: &Pricing,
        caps: &Caps,
    ) -> Result<Self, Refusal> {
        if input_bound > Pricing::MAX_INPUT_TOKENS {
            return Err(Refusal::ContextWindow {
                input_bound,
                limit: Pricing::MAX_INPUT_TOKENS,
            });
        }
        // A caller's cap may only tighten the absolute allowance, never widen it. The default
        // published cap is `$10`; a hosted process may publish up to `HOSTED_TOTAL_CAP_MAX`.
        let absolute = Micros::parse(HOSTED_TOTAL_CAP_MAX).expect("hosted max parses");
        if caps.total() > absolute || caps.guide() > absolute {
            return Err(Refusal::Cap {
                bucket: bucket.to_owned(),
                cap: absolute,
                committed: Micros::ZERO,
                worst_case: pricing.worst_case(input_bound, max_output_tokens),
            });
        }
        let ceiling = if bucket == "guide" || purpose == "extraction" {
            caps.total.min(caps.guide)
        } else {
            caps.total
        };
        Ok(Self {
            purpose,
            bucket,
            input_bound,
            max_output_tokens,
            worst_case: pricing.worst_case(input_bound, max_output_tokens),
            ceiling,
        })
    }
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
    /// The network attempt number of its call; `0` when no request was sent.
    pub attempt: u32,
    /// This row follows an earlier failed attempt of the same call.
    pub retry: bool,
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
        let request = ReservationRequest::checked(
            purpose,
            bucket,
            input_bound,
            max_output_tokens,
            pricing,
            caps,
        )?;
        let share = self.reserve_share(&request, 1, None)?;
        Ok(Reservation {
            call_id: share.clone(),
            share,
            attempt: 1,
            worst_case: request.worst_case,
            input_bound,
            max_output_tokens,
            bucket: bucket.to_owned(),
        })
    }

    /// Reserves one attempt of an already claimed call. The attempt is numbered by the ledger,
    /// so a call can never have a third network attempt. The fields mirror `reserve`, one call
    /// plus one attempt, so it keeps its argument list.
    #[allow(clippy::too_many_arguments)]
    pub fn reserve_for_call(
        &self,
        call_id: &str,
        purpose: &str,
        bucket: &str,
        input_bound: u64,
        max_output_tokens: u64,
        pricing: &Pricing,
        caps: &Caps,
    ) -> Result<Reservation, Refusal> {
        let request = ReservationRequest::checked(
            purpose,
            bucket,
            input_bound,
            max_output_tokens,
            pricing,
            caps,
        )?;
        let used = self.network_attempts(call_id);
        if used >= 2 {
            return Err(Refusal::RetryExhausted);
        }
        let share = self.reserve_share(&request, used + 1, Some(call_id))?;
        Ok(Reservation {
            call_id: call_id.to_owned(),
            share,
            attempt: used + 1,
            worst_case: request.worst_case,
            input_bound,
            max_output_tokens,
            bucket: bucket.to_owned(),
        })
    }

    fn reserve_share(
        &self,
        request: &ReservationRequest<'_>,
        attempt: u32,
        call_id: Option<&str>,
    ) -> Result<String, Refusal> {
        let ReservationRequest {
            purpose,
            bucket,
            input_bound,
            max_output_tokens,
            worst_case,
            ceiling,
        } = *request;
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
            transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
            let share = format!("share-{:012x}", transaction.last_insert_rowid());
            let call_id = match call_id {
                Some(call_id) => call_id.to_owned(),
                None => share.clone(),
            };
            transaction.execute(
                "INSERT INTO reservations (share, call_id, attempt, purpose, bucket, worst_case, input_bound, max_output, state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'reserved')",
                params![share, call_id, attempt, purpose, bucket, worst_case.micros(), input_bound as i64, max_output_tokens as i64],
            )?;
            transaction.commit()?;
            Ok(Ok(share))
        });
        outcome.unwrap_or(Err(Refusal::LedgerUnavailable))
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
    pub fn refused(&self, call_id: &str, purpose: &str, bucket: &str) -> rusqlite::Result<String> {
        let now = self.now() as i64;
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
            let trace_id = format!("trc-{:012x}", transaction.last_insert_rowid());
            transaction.execute(
                "INSERT INTO attempts (call_id, trace_id, share, attempt, purpose, bucket, started_at, finished_at, outcome)
                 VALUES (?1, ?2, NULL, 0, ?3, ?4, ?5, ?5, 'refused')",
                params![call_id, trace_id, purpose, bucket, now],
            )?;
            transaction.execute(
                "UPDATE calls SET state = 'refused' WHERE call_id = ?1 AND state = 'started'",
                params![call_id],
            )?;
            transaction.commit()?;
            Ok(trace_id)
        })
    }

    /// A provider-side refusal of a claimed call whose first attempt was lost: traced, no
    /// reservation, no network, and it consumes the call's one retry.
    pub fn retry_refused(
        &self,
        call_id: &str,
        purpose: &str,
        bucket: &str,
    ) -> rusqlite::Result<String> {
        let now = self.now() as i64;
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
            let trace_id = format!("trc-{:012x}", transaction.last_insert_rowid());
            transaction.execute(
                "INSERT INTO attempts (call_id, trace_id, share, attempt, purpose, bucket, started_at, finished_at, outcome)
                 VALUES (?1, ?2, NULL, 2, ?3, ?4, ?5, ?5, 'refused')",
                params![call_id, trace_id, purpose, bucket, now],
            )?;
            transaction.execute(
                "UPDATE calls SET state = 'refused' WHERE call_id = ?1 AND state = 'started'",
                params![call_id],
            )?;
            transaction.commit()?;
            Ok(trace_id)
        })
    }

    /// Makes every attempt insert fail, the way a failing drive or trigger would. Test-only; it
    /// only affects a separate handle, so the ledger that must deliver the request stays usable.
    pub fn block_attempt_inserts_at(&self, path: impl AsRef<Path>) -> rusqlite::Result<()> {
        let other = Connection::open(path)?;
        other.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS block_trace BEFORE INSERT ON attempts BEGIN SELECT RAISE(FAIL, 'trace blocked'); END;",
        )
    }

    /// A success clears the window: only consecutive failures open the circuit.
    pub fn record_success(&self) -> rusqlite::Result<()> {
        self.with(|connection| {
            connection.execute("UPDATE circuit_state SET failures = 0 WHERE id = 1", [])?;
            Ok(())
        })
    }

    /// Writes the attempt's trace row durably and returns its unique trace id. An error here means
    /// nothing was traced, so the caller must not use the network or consume any result.
    pub fn begin(&self, reservation: &Reservation, purpose: &str) -> rusqlite::Result<String> {
        let now = self.now() as i64;
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
            let trace_id = format!("trc-{:012x}", transaction.last_insert_rowid());
            transaction.execute(
                "INSERT INTO attempts (call_id, trace_id, share, attempt, purpose, bucket, started_at, outcome)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'in_flight')",
                params![reservation.call_id, trace_id, reservation.share, reservation.attempt, purpose, reservation.bucket, now],
            )?;
            transaction.commit()?;
            Ok(trace_id)
        })
    }

    /// Finishes an attempt and adjusts the circuit counter atomically with it. `Ok(())` proves the
    /// row was updated exactly once; an error means the attempt is not durably accounted and the
    /// caller must not consume its result.
    pub fn finish(
        &self,
        trace_id: &str,
        outcome: &str,
        usage: Option<Usage>,
        pricing: &Pricing,
    ) -> rusqlite::Result<()> {
        let cost = usage.map(|usage| {
            pricing.cost(
                usage.input_tokens,
                usage.cached_input_tokens,
                usage.output_tokens,
            )
        });
        // Without reported usage nothing is known to be free: the reservation stays outstanding.
        let state = match usage {
            Some(_) => "settled",
            None => "uncertain",
        };
        let now = self.now() as i64;
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let updated = transaction.execute(
                "UPDATE attempts SET finished_at = ?1, outcome = ?2, input_tokens = ?3, cached_tokens = ?4, output_tokens = ?5, cost = ?6
                 WHERE trace_id = ?7 AND outcome = 'in_flight'",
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
            if updated != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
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
        })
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
        let state = self.with(|connection| {
            connection.query_row(
                "SELECT failures, last_fail FROM circuit_state WHERE id = 1",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
        });
        match state {
            // A ledger that cannot answer must not block every call: the circuit is client state,
            // and its counter is read before every network attempt.
            Err(_) => false,
            Ok((failures, last_fail)) => {
                let failures = u64::try_from(failures).unwrap_or(0);
                let last_fail = u64::try_from(last_fail).unwrap_or(0);
                breaker_open(failures, last_fail, now)
            }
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

    /// Claims the exact call so only one caller can send it. `Claim::Started` carries the call id
    /// the winner must reserve and trace under; `Claim::Finished` replays a stored outcome. The
    /// call's ownership is an explicit durable state: once started, only a durable result or a
    /// terminal refusal ends it, so a second claim in any window is `Claim::InFlight` rather than
    /// a second paid call. A claim with no state row (a database written before states existed) is
    /// `InFlight` too: ambiguous ownership is never treated as free.
    pub fn claim(&self, fingerprint: &str) -> rusqlite::Result<Claim> {
        let now = self.now() as i64;
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let existing: Option<(String, String)> = transaction
                .query_row(
                    "SELECT d.call_id, COALESCE(c.state, 'unknown') FROM dedupe d
                     LEFT JOIN calls c ON c.call_id = d.call_id WHERE d.fingerprint = ?1",
                    params![fingerprint],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            match existing {
                Some((call_id, state)) if state == "finished" || state == "refused" => {
                    let (result, trace_id): (Option<String>, Option<String>) = transaction.query_row(
                        "SELECT result_json, trace_id FROM dedupe WHERE call_id = ?1",
                        params![call_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )?;
                    transaction.commit()?;
                    Ok(Claim::Finished {
                        call_id,
                        result,
                        trace_id,
                        state,
                    })
                }
                Some((call_id, _)) => {
                    transaction.commit()?;
                    Ok(Claim::InFlight(call_id))
                }
                None => {
                    transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
                    let call_id = format!("call-{:012x}", transaction.last_insert_rowid());
                    transaction.execute(
                        "INSERT INTO dedupe (call_id, fingerprint) VALUES (?1, ?2)",
                        params![call_id, fingerprint],
                    )?;
                    transaction.execute(
                        "INSERT INTO calls (call_id, state) VALUES (?1, 'started')",
                        params![call_id],
                    )?;
                    transaction.execute("INSERT INTO trace_ids (id) VALUES (NULL)", [])?;
                    let trace_id = format!("trc-{:012x}", transaction.last_insert_rowid());
                    transaction.execute(
                        "INSERT INTO attempts (call_id, trace_id, share, attempt, purpose, bucket, started_at, finished_at, outcome)
                         VALUES (?1, ?2, NULL, 0, 'claim', 'none', ?3, ?3, 'claimed')",
                        params![call_id, trace_id, now],
                    )?;
                    transaction.commit()?;
                    Ok(Claim::Started { call_id })
                }
            }
        })
    }

    /// Drops a failed call's dedupe record so an identical request can be sent again. The
    /// attempt's trace row and settled spend stay; only the cached-answer mapping goes. A refusal
    /// or error is never a permanent answer.
    pub fn release(&self, call_id: &str) -> rusqlite::Result<()> {
        self.with(|connection| {
            connection.execute("DELETE FROM dedupe WHERE call_id = ?1", params![call_id])?;
            Ok(())
        })
    }

    /// Ends a call whose real result could not be stored for replay. It is not re-sent: a second
    /// paid call is never made for a result the caller already received.
    pub fn mark_unreplayable(&self, call_id: &str) -> rusqlite::Result<()> {
        self.with(|connection| {
            connection.execute(
                "UPDATE calls SET state = 'unreplayable' WHERE call_id = ?1 AND state = 'started'",
                params![call_id],
            )?;
            Ok(())
        })
    }

    /// Stores a finished call's outcome so an identical later call replays without any spend.
    pub fn remember(
        &self,
        call_id: &str,
        fingerprint: &str,
        trace_id: &str,
        result_json: &str,
    ) -> rusqlite::Result<()> {
        self.with(|connection| {
            let transaction = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let updated = transaction.execute(
                "UPDATE dedupe SET result_json = ?1, trace_id = ?2 WHERE call_id = ?3 AND fingerprint = ?4",
                params![result_json, trace_id, call_id, fingerprint],
            )?;
            if updated != 1 {
                return Err(rusqlite::Error::QueryReturnedNoRows);
            }
            // A terminal call is never re-opened by a late write from a superseded caller.
            transaction.execute(
                "UPDATE calls SET state = 'finished' WHERE call_id = ?1 AND state = 'started'",
                params![call_id],
            )?;
            transaction.commit()?;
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

    /// Every request that actually left the process, refusals and replays excluded. The operator
    /// trace reports it as the fake-mode request counter.
    pub fn network_requests(&self) -> u32 {
        self.with(|connection| {
            let count: u32 = connection.query_row(
                "SELECT COUNT(*) FROM attempts WHERE share IS NOT NULL AND outcome <> 'claimed'",
                [],
                |row| row.get(0),
            )?;
            Ok(count)
        })
        .unwrap_or(0)
    }

    /// How many attempts of this call reached the network.
    pub fn network_attempts(&self, call_id: &str) -> u32 {
        let count = self.with(|connection| {
            let count: u32 = connection.query_row(
                "SELECT COUNT(*) FROM attempts WHERE call_id = ?1 AND share IS NOT NULL AND outcome <> 'claimed'",
                params![call_id],
                |row| row.get(0),
            )?;
            Ok(count)
        });
        count.unwrap_or(0)
    }

    /// Every real attempt in start order: a call claim is bookkeeping, not a trace row.
    pub fn rows(&self) -> rusqlite::Result<Vec<Attempt>> {
        self.with(|connection| {
            let mut statement = connection.prepare(
                "SELECT a.call_id, a.trace_id, a.purpose, a.bucket, a.started_at, a.finished_at, a.outcome,
                        a.input_tokens, a.cached_tokens, a.output_tokens, a.cost, r.state, a.share, a.attempt
                 FROM attempts a LEFT JOIN reservations r ON r.share = a.share
                 WHERE a.outcome <> 'claimed' ORDER BY a.id",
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
                    attempt: row.get::<_, i64>(13)? as u32,
                    retry: row.get::<_, i64>(13).unwrap_or(0) > 1,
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
}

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
