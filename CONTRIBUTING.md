# Contributing to AnswerGraph

AnswerGraph is a hackathon prototype. Please discuss changes to source rights, evidence policy, public write access or paid inference in an issue before implementing them. Do not include credentials, private trace databases, cached documents or personal shopping inputs in an issue or pull request.

## Development

Follow the [README setup](README.md#local-setup). Use Node 24+, pnpm 10.34.9 and the pinned Rust toolchain. Run `pnpm check`, `pnpm test` and `pnpm e2e`; ordinary tests use fake transport and must not call a model provider. See [AGENTS.md](AGENTS.md) and the story's test contract for the required red/green evidence and functional demo.

Keep pull requests scoped to one story or clearly identified fix. Describe changed behavior, how it was tested, skipped checks and remaining risks. Label synthetic fixtures and distinguish future features from working functionality. Demonstrations should show the feature working, not only passing tests.

## Sources and models

Do not add sources without checking access permission, redistribution rights and attribution requirements. Unknown or proposed registry entries are intentionally blocked. The current live-research path is limited to three licensed Wikipedia camera articles; this is not approval to scrape manufacturer or retailer pages.

Application inference uses only `muse-ember-1.0` through the traced provider boundary. A real run requires specific human budget approval, including retries and outstanding reservations. Never use a live key merely to make a test pass.

## License

Contributions to the code are under the repository's [MIT license](LICENSE). Third-party source text and dependencies retain their own licenses. Wikipedia-derived guide text requires the attribution and CC BY-SA terms described in the guide; the code license does not replace them.
