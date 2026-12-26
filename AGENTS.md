# Instructions for agents

## Git

- Commit your changes when they are done and checked, without being asked, unless the user says not to.
- Commit in good units: one purpose each, and each passes `just check` and `just test`.
- Work on the current branch, which is almost always `main`. Never create or switch branches unless asked.
- Leave nothing finished uncommitted, whoever wrote it. Other sessions may edit this tree at the same time, so stage files by name, and leave out only what is still being edited or fails the checks.
- Never push unless asked.

## Network

- `src/etiquette.rs` has every rule and number for accessing servers. Change them only there, and keep its module docs true.
- Send every request through `http::Client`. Never add retries, prefetching or polling without asking.
