---
name: merge
description: Land the work of this worktree on the local main, then drop the worktree and its branch. Use when work is committed and checked, or when the user asks to merge or land it.
---

# Merge into main

1. Commit what is finished by the rules of `AGENTS.md`. If the user asks to rewrite the history, do that first, and check that `git diff <old tip> HEAD` is empty.
2. If your session is in the worktree, leave it but keep it, as sessions isolated in a worktree cannot run Git elsewhere. In Claude Code, this is `ExitWorktree` with `keep`, and these instructions are the request for it.
3. In the main checkout, the first entry of `git worktree list`, run `just land <your branch>`. It rebases the branch onto `main`, fast-forwards `main`, and drops the worktree and the branch. After a clean rebase, there is no need to check again.

If it says that the branch conflicts, run `git rebase main` in your worktree, resolve the conflicts so that both sides keep their intent, run `just once test check`, and land again. If `main` moved meanwhile, just land again. If it fails for another reason, or you cannot resolve a conflict, leave your branch as it is and tell the user. Never force, stash or discard anything to get through, and leave the worktrees of other sessions alone.

Never push, unless the user asks.
