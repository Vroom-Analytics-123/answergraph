//! Deterministic AnswerGraph domain logic. No network access.

pub mod clarify;
pub mod excerpt;
pub mod extraction;
pub mod fact_schema;
pub mod guides;
pub mod normalize;
pub mod offers;
pub mod ranking;
pub mod vocabulary;

/// Hash length-prefixed components so no two different claim scopes share an encoding.
pub(crate) fn stable_hash(parts: &[&str]) -> String {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

mod clock;
mod migrations;
mod payloads;
mod store;

pub use clock::{Clock, FixedClock};
pub use payloads::NewEvent;
pub use store::{
    AppendError, Envelope, EventStore, Replay, StoreError, WriterHold, carries_personal_data,
    hash_json,
};
