//! Deterministic AnswerGraph domain logic. No network access.

pub mod clarify;

mod clock;
mod migrations;
mod payloads;
mod store;

pub use clock::{Clock, FixedClock};
pub use payloads::NewEvent;
pub use store::{AppendError, Envelope, EventStore, Replay, StoreError, WriterHold, hash_json};
