# Instructions for agents

## Git

- Commit your changes when they are done and checked, without being asked, unless the user says not to.
- Commit in good units: one purpose each, and each passes `just once test`. The commit hook runs the linters on what changed, and `just check-main` checks everything after landing.
- Work in your own git worktree, on its own branch. Never edit files in the main checkout, which is only for landing.
- Start from the newer of `origin/main` and the local `main`. Claude Code creates worktrees from `origin/main`, which lacks what is landed but not pushed, so run `git merge --ff-only main` in it before anything else. This changes nothing if `origin/main` is newer. If it fails, the two have diverged, so tell the user.
- Land your work on `main` when it is committed, without being asked:
  1. Run `git rebase main` in your worktree, and resolve any conflicts so that both sides keep their intent.
  2. If there were conflicts, run `just once test check`. After a clean rebase, land without checking again.
  3. Leave the worktree but keep it, as sessions isolated in a worktree cannot run Git elsewhere. In Claude Code, this is `ExitWorktree` with `keep`, and these instructions are the request for it.
  4. In the main checkout, the first entry of `git worktree list`, run `git merge --ff-only <your branch>`.
  5. Then drop what you landed, also from there: `git worktree remove <your worktree>` and `git branch -d <your branch>`. Never add `--force` or `-D`, and leave the worktrees of other sessions alone.
- Run nothing else in the main checkout.
- If the fast-forward fails because `main` moved, enter your worktree again and start from the rebase. If it fails for another reason, or you cannot resolve a conflict, leave your branch as it is and tell the user. Never force, stash or discard anything to get through.
- The user keeps `just check-main` running, which checks `main` each time it moves and fixes it. So `main` can be broken for a short time. If something fails that you did not touch, see if it fails without your changes too. If so, leave it to `just check-main` and go on, even to landing. `refs/checks/good` is the last commit that passed.
- Leave the worktree `.claude/worktrees/check-main` alone, as `just check-main` works there.
- Leave nothing of yours finished but uncommitted or unlanded. Stage files by name.
- Never push unless asked.

## Network

- `src/etiquette.rs` has every rule and number for accessing servers. Change them only there, and keep its module docs true.
- Send every request through `http::Client`. Never add retries, prefetching or polling without asking.
