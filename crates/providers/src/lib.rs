//! The only code that may call a model: Muse Ember (`muse-ember-1.0`) through the Meta Model API.
//!
//! The client reserves the worst-case cost atomically, traces every attempt before its result is
//! used, retries once, and otherwise fails visibly. Providers only ever return proposals; the
//! deterministic core validates them and the policy decides.

pub mod ember_client;
pub mod ember_cost;
mod money;
pub mod spend_guard;
pub mod trace;
