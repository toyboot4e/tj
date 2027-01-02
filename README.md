<h1 align="center">
  <img src="website/icon.svg" alt="tj" width="112" height="112">
</h1>

<div align="center">

Competitive programming tools in one binary

**[Try tj in your browser](https://tj.toyboot4e.workers.dev)**

[![CI](https://github.com/toyboot4e/tj/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/toyboot4e/tj/actions/workflows/ci.yml)
[![License: CC0-1.0](https://img.shields.io/badge/license-CC0--1.0-blue)](LICENSE)

</div>

<table>
  <tr>
    <td width="50%" valign="top">
      <picture><img src="demo/test.svg" alt="tj test showing which words of a wrong answer differ" width="100%"></picture><br>
      🧪 <b><a href="#running-test-cases"><code>tj test</code></a></b><br>
      Runs a solution on test cases in parallel, and shows diffs.
    </td>
    <td width="50%" valign="top">
      <picture><img src="demo/submit.svg" alt="tj submit building and testing the code, submitting it, and showing that it is accepted" width="100%"></picture><br>
      🚀 <b><a href="#solving-problems"><code>tj submit</code></a></b><br>
      Tests the code and submits it to yukicoder, ShareOJ and running contests of AtCoder. Elsewhere, copies the code and opens the submission page.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <picture><img src="demo/verify.svg" alt="tj verify testing the files of a library, and running only the failed one again" width="100%"></picture><br>
      📚 <b><a href="#verifying-a-library"><code>tj verify</code></a></b><br>
      Tests a library on problems of online judges, and skips the files that didn't change.
    </td>
    <td width="50%" valign="top">
      <picture><img src="demo/standings.svg" alt="tj standings following a contest of AtCoder" width="100%"></picture><br>
      🏆 <b><a href="#atcoder"><code>tj standings</code></a></b><br>
      Follows a contest of AtCoder, and predicts performances.
    </td>
  </tr>
</table>

Targets the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli), [`aclogin`](https://github.com/key-moon/aclogin) and [`acac-cli`](https://github.com/RyosukeDTomita/acac-cli). Also supports contests of Codeforces.

- ⚡ Fast: runs files and test cases in parallel, and skips library files that passed and didn't change.
- 📦 Portable: a single binary for Linux, macOS and Windows, with CI on all three.
- 🔧 Actively maintained.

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
  login            Save a session cookie (AtCoder), an API key (yukicoder) or a login (ShareOJ)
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

`tj demo` shows what they look like, in a view with a list of commands on the left. So does [`demo`](demo/README.md), without colors.

## Supported online judges

| Judge             | Samples  | System cases        | Submit              | Check result |
|-------------------|----------|---------------------|---------------------|--------------|
| AtCoder           | ✅       | no longer published | during contests     | `watch`      |
| yukicoder         | ✅       | with an API key     | ✅                  | –            |
| Aizu Online Judge | ✅       | ✅                  | through the browser | –            |
| Library Checker   | ✅       | generated locally   | through the browser | –            |
| ShareOJ           | ✅       | not published       | ✅                  | `submit`     |
| Codeforces        | `listen` | not published       | through the browser | `watch`      |
| Others            | `listen` | –                   | –                   | –            |

>Used only on macOS. Not tested against the real thing:
>
>- Linux, and Windows apart from the tests under Wine
>- Submitting to AtCoder without the browser, yukicoder, Codeforces and ShareOJ
>- `listen` with the real extension
>- System test cases of yukicoder

## Solving problems

### AtCoder

```sh
tj login                      # login to AtCoder (set the REVEL_SESSION value)
tj new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && tj test   # run ./a.out on the samples
tj submit main.cpp --test     # submit during a contest if the samples pass, and wait for the verdict
tj watch                      # wait for the verdict after submitting in the browser
tj standings                  # follow the standings, with your favorite users
tj history                    # show what you solved in the last 4 weeks, or `--days 90`
```

- `doctor` checks your setup, and fails if any of it is broken.
- `login` asks for a session cookie, as AtCoder accepts passwords only from browsers.
- `submit` asks before it sends anything, unless you pass `--yes`, or `--test` and the samples pass. AtCoder [plans](https://atcoder.jp/posts/1457) to take submissions without a CAPTCHA only in rated contests that are running. If it asks for one, or you are not logged in, `submit` copies the code and opens the submission page instead. To copy, Linux needs `wl-copy` on Wayland, and `xclip` or `xsel` on X11.
- `submit --test` builds the file like `tj verify`, with the settings in `.verify-helper/config.toml` of the current directory. With `-c`, it runs a command instead, such as `-c ./a.out`.
- `submit` and `watch` list your latest submissions to the contest, and update them until the last one has its verdict. If the output isn't a terminal, they print only that one.
- The extension decides the language of the submission. If several match, such as for C++, `submit` asks. `--language` or `atcoder_languages` in `config.toml` chooses one by its ID or a part of its name.
- `tj submit a/main.cpp` finds the task from the path, so it works in the contest directory too.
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

For yukicoder, Aizu Online Judge, Library Checker and ShareOJ, download by URL:

```sh
tj download https://yukicoder.me/problems/no/9000
```

For the rest and Codeforces gyms, `tj listen` outside of a contest directory saves samples to `<problem name>/test`.

System test cases of yukicoder and submitting there need an API key, from `tj login yukicoder` or `$YUKICODER_TOKEN`.

`tj login shareoj` asks for your email address and password. For an account that logs in with Google, `tj login shareoj --google` opens the browser instead, which must be on the same computer. Both save only the tokens that ShareOJ returns, which last for 30 days. `tj submit` then submits there and waits for the verdict. Without a login, it copies the code and opens the problem instead.

### Running test cases

- `tj test` runs them in parallel on half of the CPUs, up to 8. Use `-j 1` if a time is close to the limit.
- `tj test -i` browses the results: <kbd>j</kbd>/<kbd>k</kbd> choose a test case, <kbd>n</kbd>/<kbd>N</kbd> jump between failures, <kbd>d</kbd> switches between both outputs and their diff, <kbd>Space</kbd>/<kbd>Ctrl</kbd>+<kbd>B</kbd> scroll and <kbd>q</kbd> quits. <kbd>Ctrl</kbd>+<kbd>E</kbd>/<kbd>Ctrl</kbd>+<kbd>Y</kbd> scroll by a line in every view. <kbd>Shift</kbd>+<kbd>Space</kbd> scrolls back in terminals with the [keyboard protocol of Kitty](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
- Interactive views leave the terminal as it was when you quit. `tj test -i` and `tj verify -i` then print the summary.
- Verdicts have the colors of AtCoder: green for `AC` and yellow for the others.
- The mouse scrolls there and in `tj standings`, except on Windows. Hold <kbd>Shift</kbd>, or <kbd>Option</kbd> in some terminals, to select text.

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

[atcoder_languages]                   # by extension, for `tj submit`
cpp = "C++23 (GCC"
py = "PyPy"

[shareoj_languages]
cpp = "C++23 (GCC"
```

Templates go to `templates/<name>/template.json` there. They and `contest.acc.json` are compatible with `acc`.

## Verifying a library

Name a file `*.test.*` and point it at a problem:

```cpp
// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "union_find.hpp"
```

Run `tj` in the root of the library, as it looks for files, `.verify-helper/config.toml` and included headers from the current directory:

```sh
cd <library>
tj verify                     # every verification file
tj verify a.test.cpp          # chosen files
tj verify -j 1                # one program at a time, if a time is close to the limit
tj verify -i                  # browse the files and their test cases while they run
```

Files and test cases run in parallel on half of the CPUs, up to 8, with the output in order.

`tj verify -i` starts at the first failure. It has the keys of `tj test -i`, and <kbd>l</kbd>/<kbd>h</kbd> show and hide the test cases of a file, and <kbd>J</kbd>/<kbd>K</kbd> choose a file. A file shows the result of every test case and the first failure, and <kbd>d</kbd> switches to the diff there too. Quitting stops what still runs.

A file that doesn't compile gets `CE`. Languages without a separate step to compile, such as Go by default, get `RE` instead.

AtCoder and ShareOJ problems are tested only with samples.

[`examples`](examples) has a library to try this on, and solutions that get WA, TLE and CE.

### Skipping unchanged files

- Files that passed are skipped, and still count as verified, until they, their dependencies, their `LOCALCASE` files, the compiler options or `--tle` change. Use `--force` after changing data files or updating compilers.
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

C++, Go, Haskell, Java, Nim, Python, Ruby and Rust work out of the box. `tj languages` shows the commands, the dependencies and what to watch out for. `tj languages haskell` shows one of them.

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
    every file of the language under the current directory, or those from `list_dependencies`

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
    every file of the language under the current directory, or those from `list_dependencies`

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
    every file of the language under the current directory, or those from `list_dependencies`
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
    every file of the language under the current directory, or those from `list_dependencies`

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
    every file of the language under the current directory, or those from `list_dependencies`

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
    every file of the language under the current directory, or those from `list_dependencies`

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
    every `.rs` file, `Cargo.toml` and `Cargo.lock` under the current directory
  Notes:
    Files must be binaries or examples of a Cargo package
    Commands in `[languages.rs]` replace Cargo, and then the files are handled like those of other languages

Others
  Verification files:
    `*.test.*`, files with `UNITTEST`
  Commands:
    `compile`, which is optional, and `execute` in the settings
  Settings:
    `[languages.<extension>]`
  Verified again after changes in:
    every file of the language under the current directory, or those from `list_dependencies`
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

The seven files of [`examples/library`](examples/library), with their 164 test cases already downloaded:

|                 | `oj-verify` | `tj verify` |
|-----------------|-------------|-------------|
| `-j 1`          | 20.7 s      | 20.0 s      |
| `-j 4`          | 15.0 s      | 7.7 s       |
| Nothing changed | 0.52 s      | 0.01 s      |

Means on an Apple M5 with 10 cores and Clang 23. To measure it yourself, run `nix develop --command just bench` in [`tools`](tools).

16 files of a C++ library, on the test cases of Library Checker:

|                   | `oj-verify -j 1` (default) | `oj-verify -j 5` | `tj verify -j 1` | `tj verify -j 5` (default on 10 cores) |
|-------------------|----------------------------|------------------|------------------|----------------------------------------|
| No cache          | 327 s                      | 272 s            | 112 s            | 45 s                                   |
| Test cases cached | 92 s                       | 61 s             | 70 s             | 23 s                                   |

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
| `api.share-oj.net` | 1s |
| `kenkoooo.com` | 2s |
| Others | 1s |

- Up to 4 requests for the test cases of Aizu Online Judge can overlap. Other downloads from a judge go one by one.
- `tj verify` downloads the test cases of later files while it runs earlier ones. `tj new` and `tj add` do the same for tasks.
- The problems of Library Checker come from GitHub. `tj` clones them once, and pulls when it needs them 24 hours after the last time, or needs a problem that is not there.
- `tj submit` sends only what you ask for, once. If AtCoder asks for a CAPTCHA, it leaves that to you in the browser.
- While waiting for a verdict, `tj` checks every 5s on AtCoder, every 3s on Codeforces and every 3s on ShareOJ, for up to 30 minutes.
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
just once test    # skip it if it passed before on the same files. Takes several recipes
just check-main   # test and lint `main` each time it moves, and let Claude Code fix it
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
just demo          # browse the recordings in color, or print one with `just demo test`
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
