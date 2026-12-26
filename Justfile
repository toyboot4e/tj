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

test-unit:
    cargo test --all-targets

# `--all-targets` leaves doctests out
test-doc:
    cargo test --doc

# Run the tests that access the judges
test-live:
    cargo test -- --ignored

# Look for code that no test checks
mutants *args:
    cargo mutants {{ args }}

# Build the Nix package and run its checks
nix:
    nix flake check

# Install the Git hooks
setup:
    hk install

run *args:
    cargo run -- {{ args }}
