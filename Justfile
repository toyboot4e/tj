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
alias mf := mutants-fix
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

# Without a selection of targets, Cargo also builds the examples that tests run, and only once
# Run unit, integration and doc tests
test: && test-colors
    cargo test

# `--all-targets` alone builds examples only as tests, without the program that tests run
test-unit:
    cargo build --examples
    cargo test --all-targets

# Run the unit tests with colors, as in Nix builds. Otherwise they have none without a terminal
test-colors $CLICOLOR_FORCE="1":
    cargo test --lib

# `--all-targets` leaves doctests out
test-doc:
    cargo test --doc

# Show the recorded output of `tj` in this terminal, all or that of the given commands
demo *commands:
    cargo run -q -- demo {{ commands }}

# Run the commands in `demo/*.ansi` again, and update the recordings and the page with them
demo-update:
    cargo build --examples
    UPDATE_DEMO=1 cargo test --test it demo::recordings_are_current
    git diff --stat -- demo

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

# Add tests for missed mutants with Claude Code, in all code or that changed since a commit
mutants-fix commit="":
    claude "/mutants-fix {{ commit }}"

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

# Report outdated crates, Nix inputs, GitHub Actions and so on, without changing anything
outdated:
    @bun tools/update/update.ts report

# Update them in the working tree, and report what is left. `--breaking` includes breaking updates of crates
update *args:
    @bun tools/update/update.ts update {{ args }}
    git diff --stat

# Build the Nix package and run its checks
nix:
    nix flake check

# Install the Git hooks
setup:
    hk install

run *args:
    cargo run -- {{ args }}
