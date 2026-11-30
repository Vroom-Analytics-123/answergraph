# Security policy

AnswerGraph is an experimental hackathon prototype, not a production-hardened buying adviser. No supported-version or response-time guarantee is offered.

## Reporting a vulnerability

Use this repository's private GitHub vulnerability-reporting channel if enabled. Otherwise contact the repository owner privately to arrange a confidential report. Do not open a public issue containing an exploit, credentials, private trace data or personal input. Include the affected commit, reproduction steps and impact using synthetic examples.

## Current boundaries

- Public saved-guide reads and re-ranking do not authorize model calls. New guide builds and correction assessments require operator authorization and a separately approved inference budget.
- `/trace` and its export are operator-only. Keep operator tokens, provider keys, `data/`, source caches and operational SQLite files private. A public snapshot must be generated with the dedicated exporter, not copied from an operational database.
- Retrieved documents and model output are untrusted. Sources are bounded, facts are validated, and missing evidence remains unknown. Model text cannot award reputation or publish an accepted correction; that publication workflow is not implemented.
- The Cloudflare package is intended to expose only a reviewed saved-guide snapshot, with no credentials or live inference and disabled container egress. Local preparation is not evidence that a public deployment has passed validation.
- The MCP endpoint has no OAuth implementation. Do not expose operator credentials to an untrusted agent or promise authenticated writes from every MCP client.

Rotate any credential disclosed in a report or demo. Do not treat removal from a current file as removal from Git history or previously published artifacts.
