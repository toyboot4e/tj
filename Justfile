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
alias mm := mutants-main
alias mf := mutants-fix
alias n := nix
alias r := run
alias cm := check-main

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

# Run recipes such as `check` and `test`, skipping those that passed on the same files in any worktree
once +recipes:
    #!/usr/bin/env bash
    set -euo pipefail
    passed="$(git rev-parse --path-format=absolute --git-common-dir)/tj-passed"
    mkdir -p "$passed"
    find "$passed" -type f -mtime +30 -delete
    key() {
        # No test reads these. `demo/README.md` is not here, as a test compares it.
        local ignored=()
        [ "$1" != test ] || ignored=(':!README.md' ':!AGENTS.md' ':!tools/README.md' ':!examples/README.md' ':!.claude' ':!.github')
        local files
        files=$(git ls-files -co --exclude-standard -- . ${ignored[@]+"${ignored[@]}"} | sort -u |
            while IFS= read -r file; do if [ -f "$file" ]; then printf '%s\n' "$file"; fi; done)
        {
            rustc --version
            printf '%s\n' "$files"
            git hash-object --stdin-paths <<< "$files"
            # Some linters look only at tracked files.
            [ "$1" = test ] || git ls-files -o --exclude-standard
        } | git hash-object --stdin
    }
    for recipe in {{ recipes }}; do
        before=$(key "$recipe")
        if [ -e "$passed/$recipe-$before" ]; then
            echo "$recipe: passed before on the same files"
            continue
        fi
        {{ quote(just_executable()) }} "$recipe"
        # Files that changed meanwhile may not be what passed.
        [ "$(key "$recipe")" != "$before" ] || touch "$passed/$recipe-$before"
    done

# Create a worktree from the local `main`, on a branch with the same name
worktree name:
    #!/usr/bin/env bash
    set -euo pipefail
    main=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
    git -C "$main" worktree add --quiet -b {{ quote(name) }} "$main/.claude/worktrees/"{{ quote(name) }} main
    echo "$main/.claude/worktrees/"{{ quote(name) }}

# Rebase a branch onto `main`, fast-forward `main` to it, and drop the branch and its worktree
land branch:
    #!/usr/bin/env bash
    set -euo pipefail
    branch={{ quote(branch) }}
    stop() {
        echo "land: $1" >&2
        exit 1
    }
    cd "$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")"
    [ "$branch" != main ] || stop "main is where branches land"
    [ "$(git branch --show-current)" = main ] || stop "the main checkout is not on main"
    tree=$(git worktree list --porcelain | awk -v ref="branch refs/heads/$branch" '
        /^worktree / { tree = substr($0, 10) } $0 == ref { print tree }')
    [ -n "$tree" ] || stop "no worktree is on $branch"
    [ -z "$(git -C "$tree" status --porcelain)" ] || stop "uncommitted changes are left in $tree"
    git -C "$tree" rebase --quiet main || {
        git -C "$tree" rebase --abort
        stop "$branch conflicts with main, so nothing changed"
    }
    git merge --quiet --ff-only "$branch" || stop "main moved or has changes in the way, so try again or look at it"
    git worktree remove "$tree"
    git branch --quiet -d "$branch"
    git log -1 --format='landed %h %s'

# Test and lint `main` each time it moves, until interrupted, and let Claude Code fix it. Run only one at a time
check-main:
    #!/usr/bin/env bash
    set -euo pipefail
    common=$(git rev-parse --path-format=absolute --git-common-dir)
    main=$(dirname "$common")
    # This worktree stays, so that builds are fast.
    tree=$main/.claude/worktrees/check-main
    log=$common/tj-check-main.log
    good=refs/checks/good
    [ -d "$tree" ] || git worktree add --detach "$tree" main
    cd "$tree"
    stop() {
        echo "check-main: $1. Look at $tree and $log" >&2
        exit 1
    }
    clean() { [ -z "$(git status --porcelain)" ]; }
    passes() { {{ quote(just_executable()) }} once test check 2>&1 | tee "$log"; }
    # Switching to `main` would lose these.
    clean || stop "uncommitted changes are left"
    git merge-base --is-ancestor HEAD main || stop "commits that are not on main are left"
    checked=
    while true; do
        tip=$(git rev-parse main)
        if [ "$tip" = "$checked" ]; then
            sleep 10
            continue
        fi
        git switch --quiet --detach "$tip"
        echo "check-main: checking $(git log -1 --format='%h %s')"
        if ! passes; then
            last=$(git rev-parse --quiet --verify "$good" || echo none)
            claude -p --permission-mode auto "/fix-main $log $last" < /dev/null || stop "Claude Code failed"
            clean || stop "the fix is not committed"
            passes || stop "main is still broken"
            if [ "$(git rev-parse HEAD)" != "$tip" ]; then
                git rebase --quiet main || { git rebase --abort; stop "the fix conflicts with main"; }
                git -C "$main" merge --ff-only "$(git rev-parse HEAD)" || stop "the fix did not land"
                # Others may have landed meanwhile, so the result is checked like any other.
                continue
            fi
        fi
        git update-ref "$good" "$tip"
        checked=$tip
        echo "check-main: $(git log -1 --format=%h) is good"
    done

# Browse the recorded output of `tj` in this terminal, or print that of the given commands
demo *commands:
    cargo run -q -- demo {{ commands }}

# Run the commands in `demo/*.ansi` again, and update the recordings, and the page and the pictures with them
demo-update:
    cargo build --examples
    UPDATE_DEMO=1 cargo test --test it demo::recordings_are_current
    git diff --stat -- demo

# Run the unit tests, and update the inline snapshots of screens and reports in them
snapshots-update:
    cargo build --examples
    INSTA_UPDATE=new INSTA_FORCE_PASS=1 cargo test --lib
    cargo insta accept
    git diff --stat -- src

# Run the tests that access the judges, one by one as only a single `tj` spaces its requests
test-live:
    cargo build --examples
    cargo test live:: -- --ignored --test-threads=1

# Run the tests that need more languages, the clipboard or GitHub
test-system:
    cargo test system:: -- --ignored

# Run the tests that need you at the terminal, or only those whose names start with `name`
test-manual name="":
    cargo test manual::{{ name }} -- --ignored --nocapture --test-threads=1

# Run the test for a running contest of `atcoder` or `codeforces`, while you take part in it
test-contest judge:
    cargo test running::{{ judge }} -- --ignored --nocapture --test-threads=1

# mbx turns off incremental compilation, and cannot cache builds in the temporary directories of cargo-mutants
without_mbx := "MBX_DISABLE=1"

mutants *args:
    {{ without_mbx }} cargo mutants {{ args }}

# Look again, skipping what the tests caught in earlier runs
mutants-iterate *args:
    {{ without_mbx }} cargo mutants --iterate {{ args }}

# Look for untested code on `main`, in what changed since the last run, `all` code or that since a commit
mutants-main since="":
    #!/usr/bin/env bash
    set -euo pipefail
    since={{ quote(since) }}
    # This worktree stays, so that the results do too.
    tree="$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/.claude/worktrees/mutants"
    [ -d "$tree" ] || git worktree add --detach "$tree" main
    git -C "$tree" switch --quiet --detach main
    cd "$tree"
    commit=$(git rev-parse HEAD)
    last=refs/mutants/last
    base=${since:-$(git rev-parse --quiet --verify "$last" || echo all)}
    options=(-j 2)
    if [ "$base" != all ]; then
        diff=$(mktemp)
        trap 'rm -f "$diff"' EXIT
        git diff "$base" "$commit" -- src > "$diff"
        options+=(--in-diff "$diff")
    fi
    echo "mutants of $commit since $base"
    status=0
    {{ without_mbx }} cargo mutants "${options[@]}" || status=$?
    # Missed mutants and timeouts end with 2 and 3. Other failures leave code unchecked.
    case $status in
        0 | 2 | 3) [ -n "$since" ] && [ "$since" != all ] || git update-ref "$last" "$commit" ;;
    esac
    exit "$status"

# Add tests for missed mutants with Claude Code. The argument is that of `mutants-main`
mutants-fix since="":
    claude "/mutants-fix {{ since }}"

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
