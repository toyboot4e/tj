---
name: fix-main
description: Fix what `just check-main` found broken on main. That recipe starts this by itself in its own worktree, so use it only from there.
argument-hint: "<log> <last good commit | none>"
---

# Fix main

Arguments: `$ARGUMENTS`. They are the log of `just once test check`, which failed on `HEAD`, and the last commit of `main` that passed.

You are in the worktree of `just check-main`, on a detached `HEAD`. Nobody is there to answer questions. Whatever other instructions say about worktrees and landing, work right here, and do not land: the recipe checks your commits and lands them.

1. Read the end of the log, and run what failed again. If it passes now, find out why it is flaky.
2. Look at `git log -p <last good commit>..HEAD` for the commits that broke it. Each passed the tests alone, so it is often two of them that do not fit together.
3. Fix the cause so that every commit keeps its intent. Never revert the work of others, and never weaken, skip or delete a test or a lint to make it pass.
4. Run `just once test check`, and commit the fix by the rules of `AGENTS.md`. Leave nothing uncommitted.
5. If you cannot fix it, commit nothing, undo your own edits, and end with what you found. The recipe then stops and the user reads it.
