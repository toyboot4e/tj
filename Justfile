alias c := check
alias f := fix
alias d := doc
alias df := docs-fix
alias dfc := docs-fix-comments
alias t := test
alias tu := test-unit
alias td := test-doc
alias tl := test-live
alias tm := test-manual
alias tc := test-contest
alias m := mutants
alias mi := mutants-iterate
alias n := nix
alias r := run

set windows-shell := ["cmd.exe", "/C"]

default: check test

# Run every linter and formatter check
check:
    hk check --all

# Apply formatters and lint fixes
fix:
    hk fix --all

# Run unit, integration and doc tests
test: test-unit test-doc

# `--all-targets` alone builds examples only as tests, without the program that tests run
test-unit:
    cargo build --examples
    cargo test --all-targets

# `--all-targets` leaves doctests out
test-doc:
    cargo test --doc

# Run the tests that access the judges
test-live:
    cargo test live:: -- --ignored

# Run the tests that need more languages, the clipboard or GitHub
test-system:
    cargo test system:: -- --ignored

# Run the tests that need you at the terminal, or only those whose names start with `name`
test-manual name="":
    cargo test manual::{{ name }} -- --ignored --nocapture --test-threads=1

# Run the test for a running contest of `atcoder` or `codeforces`, while you take part in it
test-contest judge:
    cargo test running::{{ judge }} -- --ignored --nocapture --test-threads=1

mutants *args:
    cargo mutants {{ args }}

# Look again, skipping what the tests caught in earlier runs
mutants-iterate *args:
    cargo mutants --iterate {{ args }}

# Build the API documentation. `just doc --open` shows it in the browser
doc *args:
    cargo doc --no-deps {{ args }}

# Review and fix the docstrings with Claude Code, in all files or the given ones
docs-fix *paths:
    claude "/docs-fix {{ paths }}"

# Do the same for the other comments
docs-fix-comments *paths:
    claude "/docs-fix comments {{ paths }}"

# Print the size, speed and build time of the release build as JSON
metrics:
    @bun .github/metrics.ts measure

# Build the Nix package and run its checks
nix:
    nix flake check

# Install the Git hooks
setup:
    hk install

run *args:
    cargo run -- {{ args }}
