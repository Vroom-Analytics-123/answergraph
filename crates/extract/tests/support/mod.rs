//! Story 2.4 fixtures: a scripted transport (never a socket), a SYNTHETIC snapshot and a store.

use answergraph_core::{EventStore, FixedClock};
use answergraph_extract::extract::{EXTRACTABLE, Extractor};
use answergraph_providers::ember_client::{
    Approval, DecisionProvider, EmberClient, Request, Transport, TransportError,
};
use answergraph_providers::ember_cost::Pricing;
use answergraph_providers::spend_guard::Ledger;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

pub const T0: i64 = 1_790_000_000_000;

const BUNDLE: &str =
    include_str!("../../../../fixtures/synthetic/SYNTHETIC-answergraph-extract-documents.txt");

/// One `=== document: <name> ===` section of the SYNTHETIC fixture file.
#[allow(dead_code)]
pub fn document(name: &str) -> &'static str {
    let marker = format!("=== document: {name} ===");
    let start = BUNDLE
        .find(&marker)
        .unwrap_or_else(|| panic!("the SYNTHETIC fixture has no `{name}` document"))
        + marker.len();
    let rest = &BUNDLE[start..];
    let end = rest.find("\n=== ").unwrap_or(rest.len());
    rest[..end].trim()
}

/// The fixture documents are fragments (no title line); the title names their subject in words.
#[allow(dead_code)]
pub fn titled(name: &str) -> String {
    format!("Synthetic Camera ZX-100 — {name}\n\n{}", document(name))
}

/// The fixture's own text is written in `<th>`/`<td>` cells; readable text joins them with spaces.
#[allow(dead_code)]
pub fn snapshot(id: &str, url: &str, publisher: &str, origin: &str, text: &str) -> Value {
    json!({
        "snapshot_id": id,
        "url": url,
        "publisher": publisher,
        "origin_cluster": origin,
        "content_hash": format!("sha256:synthetic-{id}"),
        "retrieved_at": "2026-11-29T11:00:00Z",
        "rights": "excerpt_only",
        "text": text,
    })
}

/// What a scripted call does: answer with this output, or time out.
#[allow(dead_code)]
#[derive(Clone)]
pub enum Reply {
    Output(Value),
    Timeout,
}

#[allow(dead_code)]
pub fn output(facts: Value) -> Reply {
    Reply::Output(json!({ "facts": facts }))
}

/// A scripted transport shared with the test so it can count calls and read request bodies.
#[derive(Clone, Default)]
pub struct Script(Rc<RefCell<State>>);

#[derive(Default)]
struct State {
    replies: Vec<Reply>,
    /// The answer repeated once the script runs out, or a timeout when there is none.
    then: Option<Reply>,
    bodies: Vec<String>,
}

#[allow(dead_code)]
impl Script {
    /// Replies in order; once the script is exhausted every further request times out.
    pub fn new(replies: impl IntoIterator<Item = Reply>) -> Self {
        Self::state(replies, None)
    }

    /// Replies in order, then repeats the last reply for every later request.
    pub fn repeating(replies: impl IntoIterator<Item = Reply>) -> Self {
        let mut replies: Vec<Reply> = replies.into_iter().collect();
        let then = replies.last().cloned();
        Self::state(replies.drain(..), then)
    }

    fn state(replies: impl IntoIterator<Item = Reply>, then: Option<Reply>) -> Self {
        Self(Rc::new(RefCell::new(State {
            replies: replies.into_iter().collect(),
            then,
            bodies: Vec::new(),
        })))
    }

    /// Calls that reached the transport.
    pub fn calls(&self) -> usize {
        self.0.borrow().bodies.len()
    }

    /// The request body of each sent call.
    pub fn bodies(&self) -> Vec<Value> {
        self.0
            .borrow()
            .bodies
            .iter()
            .map(|body| serde_json::from_str(body).unwrap())
            .collect()
    }

    /// Fails the test when a call is attempted.
    pub fn expect_none(&self, scenario: &str) {
        assert_eq!(
            self.calls(),
            0,
            "{scenario}: expected zero Ember calls, sent {}",
            self.calls()
        );
    }
}

impl Transport for Script {
    fn send(&self, _url: &str, _key: &str, body: &str) -> Result<Value, TransportError> {
        let reply = {
            let mut state = self.0.borrow_mut();
            state.bodies.push(body.to_owned());
            match state.replies.first().cloned() {
                Some(reply) => {
                    state.replies.remove(0);
                    reply
                }
                None => state.then.clone().unwrap_or(Reply::Timeout),
            }
        };
        match reply {
            Reply::Timeout => Err(TransportError::Timeout),
            Reply::Output(fact) => Ok(json!({
                "id": "resp_synthetic",
                "status": "completed",
                "output": [{ "type": "message", "role": "assistant",
                    "content": [{ "type": "output_text", "text": fact.to_string() }] }],
                "usage": { "input_tokens": 100, "output_tokens": 20, "total_tokens": 120,
                    "input_tokens_details": { "cached_tokens": 0 } },
            })),
        }
    }
}

#[allow(dead_code)]
pub struct Harness {
    pub store: EventStore,
    pub client: EmberClient<Script>,
    pub script: Script,
    pub directory: tempfile::TempDir,
}

#[allow(dead_code)]
impl Harness {
    pub fn new(script: Script) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let ledger = Ledger::open(directory.path().join("trace.db")).unwrap();
        ledger.set_clock(|| 1_767_000_000);
        let client = EmberClient::new(
            script.clone(),
            ledger,
            Pricing::new("0.10", "0.004", "0.50").unwrap(),
            "fixture-not-a-real-api-key",
        );
        let store = EventStore::open_in_memory_with_clock(Box::new(FixedClock::new(T0))).unwrap();
        Self {
            store,
            client,
            script,
            directory,
        }
    }

    /// The client as the worker's decision provider; it never opens a socket.
    pub fn provider(&self) -> &dyn DecisionProvider {
        &self.client
    }

    /// The client's spend ledger: the worst-case reservation made before a call.
    pub fn committed(&self) -> String {
        self.client.ledger().totals().committed().to_string()
    }

    /// The request a caller hands the worker: the text, the call key, the dollar ceiling and the
    /// approval. The worker owns the schema, instructions and purpose.
    pub fn request<'a>(&self, plain: &'a str, call_key: &'a str, cap: &'a str) -> Request<'a> {
        Extractor::new().request(plain, call_key, cap, Approval::Scripted, &EXTRACTABLE)
    }
}
