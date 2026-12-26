# Instructions for agents

## Git

- Commit your changes when they are done and checked, without being asked, unless the user says not to.
- Commit in good units: one purpose each, and each passes `just once test`. The commit hook runs the linters on what changed, and `just check-main` checks everything after landing.
- Work in your own git worktree, on its own branch. For a small change, `just worktree <name>` creates one from the local `main` and prints its path. Edit, check and commit there without entering it, in as few commands as you can. Never edit files in the main checkout, which is only for landing.
- Otherwise, start from the newer of `origin/main` and the local `main`. Claude Code creates worktrees from `origin/main`, which lacks what is landed but not pushed, so run `git merge --ff-only main` in it before anything else. This changes nothing if `origin/main` is newer. If it fails, the two have diverged, so tell the user.
- Land your work on `main` when it is committed, without being asked, with the steps of `/merge` in `.claude/skills/merge/SKILL.md`.
- Run nothing else in the main checkout, except for `just worktree` and `just land`.
- The user keeps `just check-main` running, which checks `main` each time it moves and fixes it. So `main` can be broken for a short time. If something fails that you did not touch, see if it fails without your changes too. If so, leave it to `just check-main` and go on, even to landing. `refs/checks/good` is the last commit that passed.
- Leave the worktree `.claude/worktrees/check-main` alone, as `just check-main` works there.
- Leave nothing of yours finished but uncommitted or unlanded. Stage files by name.
- Never push unless asked.

## Network

- `src/etiquette.rs` has every rule and number for accessing servers. Change them only there, and keep its module docs true.
- Send every request through `http::Client`. Never add retries, prefetching or polling without asking.
