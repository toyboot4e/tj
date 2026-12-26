# Instructions for agents

## Git

- Commit your changes when they are done and checked, without being asked, unless the user says not to.
- Commit in good units: one purpose each, and each passes `just check` and `just test`.
- Work in your own git worktree, on its own branch. Never edit files in the main checkout, which is only for landing.
- Land your work on `main` when it is committed, without being asked:
  1. Run `git rebase main` in your worktree, and resolve any conflicts so that both sides keep their intent.
  2. Run `just check` and `just test` again, even if the rebase was clean.
  3. Run `git -C <main checkout> merge --ff-only <your branch>`. The main checkout is the first entry of `git worktree list`, and this is the only command to run there.
- If the fast-forward fails because `main` moved, start again from the rebase. If it fails for another reason, or you cannot resolve a conflict, leave your branch as it is and tell the user. Never force, stash or discard anything to get through.
- Leave nothing of yours finished but uncommitted or unlanded. Stage files by name.
- Never push unless asked.

## Network

- `src/etiquette.rs` has every rule and number for accessing servers. Change them only there, and keep its module docs true.
- Send every request through `http::Client`. Never add retries, prefetching or polling without asking.
