---
name: docs-fix
description: Review and fix the docstrings of tj, or its other comments when the argument is `comments`. Use when the user asks to check or fix docs, docstrings or comments, or after adding or changing documented items.
argument-hint: "[comments] [path...]"
---

# Fix docstrings or comments

Run every command at the repository root. Arguments: `$ARGUMENTS`

Without `comments`, handle only docstrings (`///` and `//!`). With `comments`, handle only the others (`//` and `/* */`). Paths limit the work to those files, and the default is all of `src`, `tests` and `examples`.

1. List them with `python3 .claude/skills/docs-fix/list.py docs [path...]` or `list.py comments [path...]`. It prints each one with the line of code below it.
2. Check each against the rules below. Read the code before changing what a comment claims: when they disagree, find out which is right, and report a bug in the code instead of documenting it.
3. Fix the violations. Leave the rest unchanged, and change nothing but comments.
4. Run `just check`, `just test-doc` and `just doc`, and fix what they report.
5. Report each change as before → after, and the claims that you could not confirm.

## Both

- Plain words and short sentences. No label, slogan or em dash.
- True now: no history, no plans, nothing about the edit that added it.
- Backticks around code. Names of judges and tools as they spell them.

## Docstrings

- The first line says what the item is or does, with a verb for functions ("Lists ..."). It never restates the name.
- Say what the signature doesn't: units, `None`, order, what a `bool` means, what fails, side effects.
- No docstring at all if the name and the type already say everything.
- Link items as [`Name`] where it helps the reader. Paths are needed for fields and other modules.
- Docstrings of `clap` arguments and commands are the `--help` text: for users, without a period at the end, and with nothing about the implementation.
- An example only where usage isn't obvious. It has to run as a doctest.

## Comments

- Only what the code can't say: a reason, a constraint from outside, or a trap. Delete the others.
- Next to the line it explains, not at the top of the function.
- If a better name or a small function would replace it, suggest that in the report instead of rewriting the code.
