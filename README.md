# tj

Command line tools for competitive programming in one binary. Targets the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli), [`aclogin`](https://github.com/key-moon/aclogin) and [`acac-cli`](https://github.com/RyosukeDTomita/acac-cli). Also supports contests of Codeforces.

> [!WARNING]
> Not mature yet: anything may change without notice, and some features have never been tested against the real judges.

## How to run

Install with Cargo:

```sh
cargo install --locked --git https://github.com/toyboot4e/tj
```

Or run with nix:

```sh
nix run --accept-flake-config github:toyboot4e/tj
```

## Commands

`tj <command> --help` shows the options of each command.

<details>
<summary>All commands</summary>

<!-- `$ cargo run -q -- --help` as text -->

```text
Command line tools for competitive programming

Usage: tj <COMMAND>

Commands:
  demo             Show what other commands look like, without running them
  doctor           Check your logins, settings, contest directory, programs and orphaned processes
  login            Save a session cookie (AtCoder) or an API key (yukicoder)
  logout           Delete saved credentials
  session          Check whether the saved credentials work
  new              Create a directory for a contest of AtCoder or Codeforces [alias: n]
  add              Add tasks to the current contest directory [alias: a]
  download         Download the test cases of a problem [aliases: d, dl]
  listen           Receive samples from the Competitive Companion browser extension
  test             Run a solution against test cases [alias: t]
  test-reactive    Connect a solution to an interactive judge [alias: t/i]
  generate-input   Generate random inputs, or look for one that breaks a solution [alias: g/i]
  generate-output  Generate the missing outputs with a reference solution [alias: g/o]
  submit           Submit a solution [alias: s]
  watch            Wait for the verdict on the latest submission to AtCoder or Codeforces [alias: w]
  standings        Follow the standings of a contest of AtCoder, with your favorite users
  history          Show what a user solved on AtCoder, day by day
  contest          Show a contest
  task             Show a task
  tasks            List the tasks of a contest
  url              Show the URL of a contest or a task
  format           Fill in a format string with a contest and a task
  config-dir       Show the directory with config.toml and templates
  templates        List the templates
  verify           Verify a library with its `*.test.*` files [aliases: run, all]
  languages        Show how `tj verify` runs each language, and which changes make it run files again
  help             Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

</details>

`tj demo` shows what they look like, as does [`demo`](demo/README.md) without colors.

## Supported online judges

| Judge             | Samples  | System cases        | Submit              | Check result |
|-------------------|----------|---------------------|---------------------|--------------|
| AtCoder           | yes      | no longer published | through the browser | `watch`      |
| yukicoder         | yes      | with an API key     | yes                 | no           |
| Aizu Online Judge | yes      | yes                 | through the browser | no           |
| Library Checker   | yes      | generated locally   | through the browser | no           |
| Codeforces        | `listen` | not published       | through the browser | `watch`      |
| Others            | `listen` | no                  | no                  | no           |

>Used only on macOS. Not tested against the real thing:
>
>- Linux, and Windows apart from the tests under Wine
>- Submitting to yukicoder and Codeforces
>- `listen` with the real extension
>- System test cases of yukicoder

## Solving problems

### AtCoder

```sh
tj login                      # login to AtCoder (set the REVEL_SESSION value)
tj new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && tj test   # run ./a.out on the samples
tj submit main.cpp            # copy the code and open the submission page
tj watch                      # wait for the verdict
tj standings                  # follow the standings, with your favorite users
tj history                    # show what you solved in the last 4 weeks, or `--days 90`
```

- `doctor` checks your setup, and fails if any of it is broken.
- `login` asks for a session cookie, and you paste the code yourself after `submit`, as AtCoder accepts both only from browsers.
- `standings` colors users by rating, and predicts performances like [ac-predictor](https://greasyfork.org/scripts/369954). It sends only the contest ID to `data.ac-predictor.com`, an unofficial server.
- `history` sends the user name to [AtCoder Problems](https://kenkoooo.com/atcoder/), an unofficial service that can lag behind. Please don't run it in a loop. It needs no login if you name a user.

### Codeforces

Codeforces shows problems only to browsers, so install [Competitive Companion](https://github.com/jmerle/competitive-companion), an extension that sends samples to `tj listen`:

```sh
tj new 1900                   # create a directory for each problem
cd 1900
tj listen                     # then click the extension on the contest page
cd a
g++ -O2 main.cpp && tj test
tj submit main.cpp            # copy the code and open the submission page
tj watch <handle>             # wait for the verdict
```

Set `codeforces_handle` in `config.toml` to omit the handle. `submit` then waits for the verdict too.

### Other judges

For yukicoder, Aizu Online Judge and Library Checker, download by URL:

```sh
tj download https://yukicoder.me/problems/no/9000
```

For the rest and Codeforces gyms, `tj listen` outside of a contest directory saves samples to `<problem name>/test`.

System test cases of yukicoder and submitting there need an API key, from `tj login yukicoder` or `$YUKICODER_TOKEN`.

### Running test cases

- `tj test` runs them in parallel on half of the CPUs, up to 8. Use `-j 1` if a time is close to the limit.
- `tj test -i` browses the results: `j`/`k` choose a test case, `n`/`N` jump between failures, space/`^B` scroll and `q` quits.
- The mouse scrolls there and in `tj standings`, except on Windows. Hold Shift, or Option in some terminals, to select text.

### Finding a failing case

Generate random inputs until your solution and a naive one disagree:

```sh
tj generate-input 'python3 gen.py {seed}' -c ./naive --hack ./a.out
```

### Settings

Put `config.toml` in the directory that `tj config-dir` shows. Every setting is optional:

```toml
template = "cpp"
task_choice = "all"                   # inquire, all, none, rest or next
contest_dirname_format = "{ContestID}"
task_dirname_format = "{tasklabel}"
test_dirname_format = "tests"
codeforces_handle = "<your handle>"
```

Templates go to `templates/<name>/template.json` there. They and `contest.acc.json` are compatible with `acc`.

## Verifying a library

Name a file `*.test.*` and point it at a problem:

```cpp
// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "union_find.hpp"
```

```sh
tj verify                     # every verification file
tj verify a.test.cpp          # chosen files
tj verify -j 4                # up to 4 programs at the same time, with the output in order
```

AtCoder problems are tested only with samples.

### Skipping unchanged files

- Files that passed are skipped until they, their dependencies, their `LOCALCASE` files, the compiler options or `--tle` change. Use `--force` after changing data files or updating compilers.
- Dependencies are exact for C++. In other languages, every file of the language under the current directory counts, so changes outside of it go unnoticed. `tj verify --list-dependencies <file>` shows the files that count. If some are missing, run `tj` in a directory above them, or configure `list_dependencies`.
- They also run again when Library Checker changes the test cases, which `tj` looks for once a day.
- On CI, keep `.verify-helper/cache` between runs, and `~/.cache/tj` too if you use Library Checker.

### Several machines

`--split-size` and `--split-index` split the files between the jobs of CI. On GitHub Actions:

```yaml
strategy:
  fail-fast: false
  matrix:
    index: [0, 1, 2, 3]
steps:
  # Check out the library, install tj and restore the cache of this index.
  - run: tj verify --split-size 4 --split-index ${{ matrix.index }}
```

- Hashes of the paths decide, so new files don't move the others between jobs. Small libraries can split unevenly.
- Files for the same judge stay in one job, except for Library Checker, so that the requests are still spaced out.

### Attributes

| Attribute                          | Meaning                                                             |
|------------------------------------|---------------------------------------------------------------------|
| `PROBLEM <url>`                    | The problem to test against                                         |
| `LOCALCASE <directory>`            | Test against your own `*.in` and `*.out` files                      |
| `STANDALONE`                       | Only run the program and check its exit status                      |
| `UNITTEST <variable>`              | Check the result of unit tests in an environment variable           |
| `ERROR <tolerance>`                | Compare floating point numbers with this absolute or relative error |
| `TLE <seconds>`                    | Time limit                                                          |
| `MLE <megabytes>`                  | Memory limit                                                        |
| `IGNORE`                           | Skip the file                                                       |
| `IGNORE_IF_GCC`, `IGNORE_IF_CLANG` | Skip the file for that compiler                                     |

Write them after `verification-helper:` or `competitive-verifier:`, or in C++ as `#define PROBLEM "<url>"` if there are no such comments.

With `LOCALCASE`, `./cases` is relative to the file and `//cases` to the current directory.

`UNITTEST` is for tests that another tool runs, such as `go test`. The file passes if the variable is set, unless it is `false` or `0`. Any file name works, and the result is never remembered. For `UNITTEST GOTEST_RESULT` on GitHub Actions:

```yaml
- id: unittest
  run: go test ./...
  continue-on-error: true
- run: tj verify
  env:
    GOTEST_RESULT: ${{ steps.unittest.outcome == 'success' }}
```

### Languages

C++, Go, Haskell, Java, Nim, Python, Ruby and Rust work out of the box. `tj languages` shows the commands, the dependencies and what to watch out for, such as with Cabal. `tj languages haskell` shows one of them.

<details>
<summary>All languages</summary>

<!-- `$ cargo run -q -- languages` as text -->

```text
C++
  Extensions:
    `.cpp`, `.hpp`, `.cc`, `.h`
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    every one of `g++` and `clang++` in `$PATH`
  Settings:
    `[[languages.cpp.environments]]`
  Verified again after changes in:
    exactly the files that the compiler reads, except system headers

Go
  Extensions:
    `.go`
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    `go run {path}`
  Settings:
    `[languages.go]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`

Haskell
  Extensions:
    `.hs`
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    `runghc {path}`
  Settings:
    `[languages.haskell]`
    `[languages.hs]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`
  Notes:
    Cabal configures the project again whenever `$PATH` changes, and `tj` from Nix adds its own `git` to `$PATH`. So `cabal run` or `cabal list-bin` inside `tj` slows down both itself and the next `cabal build` outside
    In `tj test`, run the program itself: `cabal build a && tj test -c "$(cabal list-bin a)"`
    In `execute`, give Cabal another directory: `cabal run -v0 --builddir=dist-tj a`
    Stack is not affected

Java
  Extensions:
    `.java`
  Verification files:
    `*.test.*`, `*_test.java`, files with `UNITTEST`
  Commands:
    `java {path}` for `.test.java` files
    `javac` and `java` for others
  Settings:
    `[languages.java]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`
  Notes:
    The package of a class must match its directory, except in `.test.java` files

Nim
  Extensions:
    `.nim`
  Verification files:
    `*.test.*`, `*_test.nim`, files with `UNITTEST`
  Commands:
    `nim cpp -p:. -o:{tempdir}/a.out --nimcache:{tempdir}/nimcache -d:release --hints:off {path}`
    `{tempdir}/a.out`
  Settings:
    `[[languages.nim.environments]]`
    `[languages.nim]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`

Python
  Extensions:
    `.py`
  Verification files:
    `*.test.py*`, files with `UNITTEST`
  Commands:
    `env PYTHONPATH={basedir} python3 {path}`
  Settings:
    `[languages.py]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`

Ruby
  Extensions:
    `.rb`, `.ruby`
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    `ruby {path}`
  Settings:
    `[languages.rb]`
    `[languages.ruby]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`

Rust
  Extensions:
    `.rs`
  Verification files:
    `*.test.*`, files with `PROBLEM`, files with `LOCALCASE`, files with `UNITTEST`
  Commands:
    `cargo build --release`
  Settings:
    `[languages.rs]`
  Verified again after changes in:
    every `.rs` file, `Cargo.toml` and `Cargo.lock` under the directory where `tj` runs
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files
  Notes:
    Files must be binaries or examples of a Cargo package
    Commands in `[languages.rs]` replace Cargo, and then the files are handled like those of other languages
    Build scripts with `rerun-if-env-changed=PATH` run again whenever `$PATH` changes, and `tj` from Nix adds its own `git` to it. Other packages are not affected

Others
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    `compile`, which is optional, and `execute` in the settings
  Settings:
    `[languages.<extension>]`
  Verified again after changes in:
    every file of the language under the directory where `tj` runs, as it can't tell what a file imports
    Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory above all of the files, or set `list_dependencies`
```

</details>

Change how to run them or add languages in `.verify-helper/config.toml`:

```toml
# The default is every one of g++ and clang++ in $PATH.
[[languages.cpp.environments]]
CXX = "g++"
CXXFLAGS = ["-std=c++20", "-O2"]

[[languages.nim.environments]]
compile_to = "c"             # default: "cpp"
NIMFLAGS = ["-d:release"]

# Haskell and Ruby go by their names, as in oj-verify.
[languages.haskell]
execute = "stack runghc {path}"

# Any other language, by file extension. `compile` is optional.
[languages.d]
compile = "dmd -of={tempdir}/a.out {path}"
execute = "{tempdir}/a.out"
list_dependencies = "./list-dependencies.sh {path}"  # optional, prints a path per line
```

Commands can use `{path}`, `{basedir}` and `{tempdir}`.

### Speed

Seven files of [maspypy/library](https://github.com/maspypy/library), with 130 test cases already downloaded:

|                 | `oj-verify` | `tj verify` |
|-----------------|-------------|-------------|
| `-j 1`          | 18.1 s      | 14.8 s      |
| `-j 4`          | 12.8 s      | 4.9 s       |
| Nothing changed | 0.3 s       | under 0.1 s |

Medians of three runs on a 10-core Apple silicon Mac, with a slightly patched library under Rosetta.

## Windows

C++ needs `g++` or `clang++` from [MinGW-w64](https://www.mingw-w64.org/). Differences:

- `tj test` runs `./a.exe` by default.
- `\` separates paths in commands instead of escaping characters.
- `cmd` in `template.json` runs in `cmd.exe`, so write `%TASK_ID%` instead of `$TASK_ID`.
- `tj verify` gives C++ programs a 256 MB stack with the default flags. With your own flags, pass `-Wl,--stack=0x10000000` to `g++`. For Rust, set the linker option in `.cargo/config.toml`.

## Files

The defaults are `~/.config` for `$XDG_CONFIG_HOME`, `~/.local/share` for `$XDG_DATA_HOME` and `~/.cache` for `$XDG_CACHE_HOME`.

<!-- `> awk -F '"' 'BEGIN { print "| Path | Content |\n|---|---|" } /^\/\/\/ / { doc = substr($0, 5) } /^pub const / { printf "| \140%s\140 | %s |\n", $2, doc }' src/paths.rs` -->

<!-- BEGIN mdsh -->
| Path | Content |
|---|---|
| `$XDG_CONFIG_HOME/tj/config.toml` | Settings for contests and submission |
| `$XDG_CONFIG_HOME/tj/templates` | Templates, each in a directory with its name |
| `$XDG_DATA_HOME/tj/session.json` | Saved credentials |
| `$XDG_CACHE_HOME/tj/library-checker-problems` | Clone of the Library Checker problems, to generate test cases |
| `$XDG_CACHE_HOME/tj/library-checker-checkers` | Compiled checkers of Library Checker, which many problems share |
| `$XDG_CACHE_HOME/tj/atcoder-submissions` | Latest submissions of users to AtCoder, for `tj history` |
| `.verify-helper/config.toml` | Settings of `tj verify` |
| `.verify-helper/.gitignore` | Created by `tj verify` to ignore its cache |
| `.verify-helper/cache` | Test cases and temporary builds of `tj verify` |
| `.verify-helper/cache/verified` | Records of the files that passed |
| `contest.acc.json` | Tasks of a contest, in the contest directory |
| `template.json` | Definition of a template, in the directory of the template |
| `test` | Test cases by default |
| `tests` | Test cases in the task directories of a contest by default |
<!-- END mdsh -->

## Etiquette

Every HTTP request follows [`src/etiquette.rs`](src/etiquette.rs). The spacing is for each host, within one run of `tj`.

<!-- `> cargo run -q --example etiquette` -->

<!-- BEGIN mdsh -->
| Host | Time between requests |
|---|---|
| `atcoder.jp` | 1s |
| `codeforces.com` | 2s |
| `yukicoder.me` | 1s |
| `judgeapi.u-aizu.ac.jp` | 1s |
| `judgedat.u-aizu.ac.jp` | 100ms |
| `kenkoooo.com` | 2s |
| Others | 1s |

- Up to 4 requests for the test cases of Aizu Online Judge can overlap. Other downloads from a judge go one by one.
- `tj verify` downloads the test cases of later files while it runs earlier ones.
- The problems of Library Checker come from GitHub. `tj` clones them once, and pulls when it needs them 24 hours after the last time, or needs a problem that is not there.
- While waiting for a verdict, `tj` checks every 5s on AtCoder and every 3s on Codeforces, for up to 30 minutes.
- `tj standings` updates the standings every 60s while it is open, for up to 6 hours.
- `tj standings` gets the data for performances from the server of ac-predictor once, when it starts, with up to two requests.
- `tj history` sends AtCoder Problems one request for every 500 submissions, so usually one each time you run it. It keeps the submissions, and asks only for those since 48 hours before the last one.
- The User-Agent is `tj/0.1.0 (+https://github.com/toyboot4e/tj)`.
<!-- END mdsh -->

[ast-grep](ast-grep/rules/no-direct-http.yml) and [cargo-deny](deny.toml) reject HTTP code that bypasses these rules.

## Not included

- Bundling (`oj-bundle`)
- Generating documents (`oj-verify docs`)
- C# scripts (`.csx`)
- System test cases of AtCoder, which are no longer published

## Development

The tools come from Nix: run `direnv allow` once with [nix-direnv](https://github.com/nix-community/nix-direnv). Entering the shell also installs the Git hooks.

`cargo` goes through [mbx](https://github.com/jdx/mr-boxington) there, which shares builds between worktrees. It moves `target` to its cache and links to it, unless `MBX_TARGET_VIEWS=0`.

```sh
just              # lint and test
just test-live    # run the tests that access the judges
just test-system  # needs Python, Ruby, Go, Java and GitHub, and overwrites the clipboard
just test-manual  # needs you at the terminal, accounts and Competitive Companion
just mutants-main # look for untested code in what changed on `main` since the last run
just outdated     # report outdated dependencies and tools
just update       # update them, without committing. `--breaking` includes breaking updates of crates
```

- `just test-manual` submits with your accounts, so `tj login` first. Pass the start of a name to choose tests, such as `just test-manual listens`.
- GitHub Actions runs `just test-live` every week, as the judges can change their pages at any time. It needs no account or API key.
- `just test-contest atcoder` or `codeforces` leads you through what only a running contest shows, while you take part in one. You submit your own solution to A.
- `git push` runs Clippy for Windows first, which is too slow for each commit.
- On Windows, `just test` needs only Rust and a C++ compiler. Run `just check` in WSL.

### Output

`just test` runs the commands in `demo/*.ansi` again, and fails if the output differs, apart from the time and the memory. After changing it on purpose, update the recordings and review the diff:

```sh
just demo          # show the recordings in color, or `just demo test` for one
just demo-update   # run the commands again and update `demo`
```

To record another command, add a line such as `$ tj history --days 7`. The window has 80 columns, unless a line such as `$ # In a window with 60 columns` comes first. `tests/it/demo.rs` creates the files and pages that the commands see. This needs Unix.

## License

[CC0 1.0](LICENSE), for this repository only. Dependencies have their own licenses.

A rewrite in Rust, not a translation or a copy, but the behavior and file formats follow these tools, whose source code was read as a reference:

| Tool                                                                                                                                                                                                                    | License                |
|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|------------------------|
| [online-judge-tools](https://github.com/online-judge-tools/oj), its [API client](https://github.com/online-judge-tools/api-client) and [verification-helper](https://github.com/online-judge-tools/verification-helper) | MIT, Kimiyuki Onaka    |
| [atcoder-cli](https://github.com/Tatamo/atcoder-cli)                                                                                                                                                                    | BSD-3-Clause, Tatamo   |
| [aclogin](https://github.com/key-moon/aclogin)                                                                                                                                                                          | MIT, key-moon          |
| [acac-cli](https://github.com/RyosukeDTomita/acac-cli)                                                                                                                                                                  | MIT, Ryosuke D. Tomita |

Thanks to their authors.
