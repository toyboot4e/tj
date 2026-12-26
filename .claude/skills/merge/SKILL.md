---
name: merge
description: Land the work of this worktree on the local main, then drop the worktree and its branch. Use when work is committed and checked, or when the user asks to merge or land it.
---

# Merge into main

1. Commit what is finished by the rules of `AGENTS.md`. If the user asks to rewrite the history, do that first, and check that `git diff <old tip> HEAD` is empty.
2. Run `git rebase main` in your worktree, and resolve any conflicts so that both sides keep their intent.
3. If there were conflicts, run `just once test check`. After a clean rebase, land without checking again.
4. Leave the worktree but keep it, as sessions isolated in a worktree cannot run Git elsewhere. In Claude Code, this is `ExitWorktree` with `keep`, and these instructions are the request for it.
5. In the main checkout, the first entry of `git worktree list`, run `git merge --ff-only <your branch>`.
6. Then drop what you landed, also from there: `git worktree remove <your worktree>` and `git branch -d <your branch>`. Never add `--force` or `-D`, and leave the worktrees of other sessions alone.

If the fast-forward fails because `main` moved, enter your worktree again and start from the rebase. If it fails for another reason, or you cannot resolve a conflict, leave your branch as it is and tell the user. Never force, stash or discard anything to get through.

Never push, unless the user asks.
