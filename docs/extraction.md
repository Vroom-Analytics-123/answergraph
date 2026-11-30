# What extraction does, in plain words

Story 2.4 turns a retrieved camera page into a small set of checked facts. This note explains the
vocabulary in everyday terms, what gets compared and why, and how far the design scales today.
It describes the intent behind `crates/extract/` and the excerpt gate in `crates/core/src/excerpt.rs`.

## The pieces

A camera (say the synthetic "Synth Camera ZX-100") is described across many web pages. Each page is
a **document**. From it we keep **facts**, and each fact has four parts:

| Part | Meaning | Example |
| --- | --- | --- |
| **subject** | which camera | `synthetic-camera-zx-100` |
| **predicate** | which property | `weight` |
| **value and unit** | the measurement | `410`, `g` |
| **qualifier** | the scope of the measurement | *without battery or memory card* |

Every fact also has a **receipt**, called an **excerpt**: the exact words on the page that state it,
such as the table row `Weight (without battery or memory card): 410 g`. A fact without a receipt is
not kept.

## What is compared

Every fact, whether read by the table parser or proposed by the language model, passes the same
**gate** with three checks:

1. **Is the text really there?** The receipt is looked up in the stored page text, character by
   character. A quote the page never wrote fails as *excerpt not found*.
2. **Is it the right camera?** A fact's subject must be the page's own subject. A row about the
   ZX-200 inside a ZX-100 page never becomes a ZX-100 fact. A table row is judged under the
   heading above it, so a row does not have to repeat the model name.
3. **Do the words say what we claim?** The receipt must contain the value (`410`), a unit that
   measures that property (grams for weight, never frames per second), and the same scope words.
   "Without battery" never stands for "with battery".

The language model is treated like a stranger's note, never as truth. Its answer is a *proposal*
that the gate tests against the page's own words.

## Why

- **Trust:** any fact can be shown next to its own receipt on a real page, so a wrong answer is
  visible rather than hidden in a model's confidence.
- **Cost:** structured markup and spec tables are read without any model call. Only the properties
  the page does not already state are sent to the model, which is what costs money. A page that was
  already extracted is recognised by its content hash and costs nothing on a re-run.

So "extract" means: turn a page into a few (subject, property, value, receipt) records. "Compare"
means: check each receipt against the page's own text and against what the shared pool already
holds.

## How far it scales

**Scales well**

- Parsing is local and cheap, and the paid part shrinks as pages already state more properties.
- An unchanged page is skipped by content hash, so re-runs add no cost.
- One gate covers every source, so a new source type reuses the same checks.

**Scales with deliberate effort**

- **Breadth:** the gate understands only the properties and phrasings it has been taught. Adding a
  property (say battery life) means adding its words, its units and its scope phrases.
- **Page variation:** real pages word the same fact differently, and tables vary in layout. Reading
  rules are tuned per kind of page, which is where most of the effort goes.

**Not built yet**

- The worker handles one document per call. Running many pages at once, retrying them, and
  deduplicating across a large shared pool is a later layer; the current design does not carry it.