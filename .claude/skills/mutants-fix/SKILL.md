---
name: mutants-fix
description: Run cargo-mutants on tj and add tests for the mutants that no test catches, then land them. Use when the user asks to run or fix mutants, or to look for untested code. An argument limits it to code changed since that commit.
argument-hint: "[commit]"
---

# Fix missed mutants

Argument: `$ARGUMENTS`

1. Work in your own worktree as `AGENTS.md` says, up to date with `main`.
2. Start the run in the background, so that you are told when it ends:
   - Without an argument, copy `mutants.out` of the main checkout into the worktree if it exists, which only reads from there. Then run `just mutants-iterate -j 2`, which skips what earlier runs caught. It can take hours, as mutants whose line moved run again.
   - With a commit, save `git diff <commit> HEAD -- src` to a file outside of the repository and run `just mutants -j 2 --in-diff <file>`.
3. Tell the user how many mutants there are. The run uses its own copy of the code, so write tests for the entries of `mutants.out/missed.txt` while it goes on.
4. Add tests by the rules below.
5. When it ends, run `just mutants -j 2 --re <regex>` for the mutants that you handled and for those in `timeout.txt` that look like false alarms of a busy computer. Fix what is still missed.
6. Commit and land as `AGENTS.md` says.
7. Report how many were missed and are caught now, and list the rest with the reason for each.

## Tests

- Check behavior that a user or a caller can see. Never repeat the code in a test just to catch a mutant.
- Never access the network, not even when the test fails. Use `Client::fake` in unit tests, and `Project::offline` or `run_in_terminal` in `tests/it`. If a command ignores the client that it is given, fix the command first.
- Never write to the real home directory or to the repository.
- Do not depend on timing where the order of events can tell the same.
- A mutant can reveal a bug. Fix the bug in its own commit.

## What to leave

- Mutants that change nothing visible, or only speed, are not worth a test. Neither is a change to the code just to make them testable.
- Mutants in `timeout.txt` are noticed, as they hang the tests.
