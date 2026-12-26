# Instructions for agents

## Git

- Commit in good units: one purpose each, and each passes `just once test`. The commit hook runs the linters on what changed.
- Stage files by name.
- Never push unless asked.

## Network

- `src/etiquette.rs` has every rule and number for accessing servers. Change them only there, and keep its module docs true.
- Send every request through `http::Client`. Never add retries, prefetching or polling without asking.
