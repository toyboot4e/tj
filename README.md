# tj

Command line tools for competitive programming in one binary. Targets the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli), [`aclogin`](https://github.com/key-moon/aclogin) and [`acac-cli`](https://github.com/RyosukeDTomita/acac-cli). Also creates contest directories for Codeforces, and shows submission results for AtCoder and Codeforces.

> [!WARNING]
> `tj` is not mature yet. Commands, options and file formats may change without notice, and some features have never been tested against the real judges.

## How to run

Run with nix:

```sh
nix run github:toyboot4e/tj
```

Or install with Cargo:

```sh
cargo install --locked --git https://github.com/toyboot4e/tj
```

## Commands

<!-- `$ cargo run -q -- --help` -->

```
Command line tools for competitive programming

Usage: tj <COMMAND>

Commands:
  demo             Show what other commands look like, without running them
  doctor           Check your logins, settings, contest directory and programs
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
  help             Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

`tj <command> --help` shows the options of each command.

`tj demo` shows what the commands look like, or `tj demo test history` for chosen ones. [The same is in `demo`](demo/README.md), without colors.

## Supported online judges

| Judge                 | Samples  | System cases        | Submit              | Result  |
|-----------------------|----------|---------------------|---------------------|---------|
| AtCoder               | yes      | no longer published | through the browser | `watch` |
| yukicoder             | yes      | with an API key     | yes                 | no      |
| Aizu Online Judge     | yes      | yes                 | through the browser | no      |
| Library Checker       | yes      | generated locally   | through the browser | no      |
| Codeforces            | `listen` | not published       | through the browser | `watch` |
| Others                | `listen` | no                  | no                  | no      |

Implemented but not tested against the real thing:

- Linux
- Submitting to yukicoder and Codeforces
- `listen` with the real extension
- Downloading system test cases of yukicoder, which needs an API key
- Anything that needs a login, such as running contests of AtCoder and `watch` there
- Windows, apart from the tests under Wine

Written for Linux, macOS and Windows, but used only on macOS.

## Solving problems

### AtCoder

```sh
tj login                      # for running contests and `tj watch`
tj new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && tj test   # run ./a.out on the samples
tj submit main.cpp            # copy the code and open the submission page
tj watch                      # wait for the verdict
tj standings                  # follow the standings, with your favorite users
tj history                    # show what you solved in the last 4 weeks, or `--days 90`
```

`tj doctor` checks your logins, settings, templates, contest directory and programs, and fails if any of them is broken.

AtCoder accepts logins and submissions only from browsers, so `login` asks for a session cookie, and you paste the code yourself after `submit`.

`standings` colors the users by their rating, that before the contest if the results are final. It predicts the performances (`perf`) in rated contests from the current ranks, like [ac-predictor](https://greasyfork.org/scripts/369954). It gets the past performances of the participants from `data.ac-predictor.com`, the unofficial server of ac-predictor, and sends only the contest ID there.

`history` gets the submissions from [AtCoder Problems](https://kenkoooo.com/atcoder/), an unofficial service that can lag behind AtCoder. It sends the user name there, and a request each time, so please don't run it in a loop. Give it a user to use it without a login.

### Codeforces

Codeforces shows problems only to browsers. Install [Competitive Companion](https://github.com/jmerle/competitive-companion), a browser extension that sends samples to `tj listen`:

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

Download samples of yukicoder, Aizu Online Judge and Library Checker by URL:

```sh
tj download https://yukicoder.me/problems/no/9000
```

For other judges and Codeforces gyms, run `tj listen` outside of a contest directory. It saves samples to `<problem name>/test`.

To use system test cases of yukicoder or submit there, save an API key with `tj login yukicoder` or set `$YUKICODER_TOKEN`.

### Running test cases

`tj test` runs test cases in parallel, and shows the results in the order of their names. What the solution prints to stderr appears with the test case it belongs to.

It uses half of the CPUs, up to 8, as programs that compete for the CPU take longer. Use `-j 1` if a time is close to the limit.

`tj test -i` opens a view to browse the results while the test cases run, with the full input, output, expected output and stderr of each. `j` and `k` choose a test case, `n` and `N` go to the next and the previous failure, space and `^B` scroll, and `q` quits.

The scroll bars of `tj test -i` and `tj standings` can be dragged or clicked, and the wheel scrolls too, except on Windows. To select text with the mouse, hold Shift, or Option in some terminals.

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

Templates go to `templates/<name>/template.json` in the same directory. Templates and `contest.acc.json` are compatible with `acc`.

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

Files that passed are skipped until they, their dependencies, the compiler options or `--tle` change. Use `--force` after changing data files or updating compilers, as `tj` may not notice that.

Dependencies are exact for C++. For other languages, every file of the same language counts, unless you configure `list_dependencies`.

On CI, keep `.verify-helper/cache` between runs. It has the test cases and the records of what passed.

### Attributes

| Attribute                          | Meaning                                                             |
|------------------------------------|---------------------------------------------------------------------|
| `PROBLEM <url>`                    | The problem to test against                                         |
| `STANDALONE`                       | Only run the program and check its exit status                      |
| `ERROR <tolerance>`                | Compare floating point numbers with this absolute or relative error |
| `TLE <seconds>`                    | Time limit                                                          |
| `MLE <megabytes>`                  | Memory limit                                                        |
| `IGNORE`                           | Skip the file                                                       |
| `IGNORE_IF_GCC`, `IGNORE_IF_CLANG` | Skip the file for that compiler                                     |

Write them after `verification-helper:` or `competitive-verifier:`. C++ files without such comments can use `#define PROBLEM "<url>"` and so on.

### Languages

C++, Go, Haskell, Java, Nim, Python, Ruby and Rust work out of the box, with two rules:

- Rust files must be binaries or examples of a Cargo package.
- The package of a Java class must match its directory, except in `.test.java` files.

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

Verifying seven files of [maspypy/library](https://github.com/maspypy/library), with 130 test cases already downloaded:

| | `oj-verify` | `tj verify` |
|---|---|---|
| `-j 1` | 18.1 s | 14.8 s |
| `-j 4` | 12.8 s | 4.9 s |
| Nothing changed | 0.3 s | under 0.1 s |

Medians of three runs on an Apple silicon Mac with 10 cores, on a slightly patched library built for x86-64 and run under Rosetta.

## Windows

C++ needs `g++` or `clang++` from [MinGW-w64](https://www.mingw-w64.org/). The differences from other systems are:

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

[`src/etiquette.rs`](src/etiquette.rs) declares how `tj` treats the judges, and every HTTP request follows it. The spacing is for each host, within one run of `tj`.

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
- While waiting for a verdict, `tj` checks every 5s on AtCoder and every 3s on Codeforces, for up to 30 minutes.
- `tj standings` updates the standings every 60s while it is open, for up to 6 hours.
- `tj standings` gets the data for performances from the server of ac-predictor once, when it starts, with up to two requests.
- `tj history` sends AtCoder Problems one request for every 500 submissions, so usually one each time you run it. It keeps the submissions, and asks only for those since 48 hours before the last one.
- The User-Agent is `tj/0.1.0 (+https://github.com/toyboot4e/tj)`.
<!-- END mdsh -->

Two linters keep requests from bypassing these rules. [ast-grep](ast-grep/rules/no-direct-http.yml) rejects direct use of the HTTP library, `ureq`, outside of `src/http.rs`, and [cargo-deny](deny.toml) rejects other common HTTP crates. [hk](hk.pkl) runs both in the pre-commit hook and on CI.

## Not included

- Bundling (`oj-bundle`)
- Generating documents (`oj-verify docs`)
- C# scripts (`.csx`)
- System test cases of AtCoder, which are no longer published

## Development

The tools come from Nix. With [nix-direnv](https://github.com/nix-community/nix-direnv), run `direnv allow` once to load them whenever you enter the directory.

```sh
just setup        # install the Git hooks, once
just              # lint and test
just test-live    # run the tests that access the judges
just test-system  # needs Python, Ruby, Go, Java and GitHub, and overwrites the clipboard
just test-manual  # needs you at the terminal, accounts and Competitive Companion
just mutants      # look for untested code
```

`just test-manual` submits to AtCoder, Codeforces and yukicoder with your accounts. Pass the start of a name to choose tests, such as `just test-manual listens`. Save credentials with `tj login` first.

Some behavior shows only while a contest is running. Take part in one and run `just test-contest atcoder` or `just test-contest codeforces`, which leads you through creating the contest directory, submitting your own solution to A and watching the verdict.

On Windows, `just test` needs only Rust and a C++ compiler. The linters of `just check` come from Nix, so run them in WSL.

### Output

`demo/*.ansi` has the output of real runs with example data. `tj demo` shows it, and `just test` runs the commands again and fails if anything differs, apart from the time and the memory. After changing the output on purpose, update the recordings and review the diff:

```sh
just demo          # show the recordings in color, or `just demo test` for one
just demo-update   # run the commands again and update `demo`
```

To record another command, add a line such as `$ tj history --days 7` to a recording. The window has 80 columns, unless a line such as `# In a window with 60 columns` comes first. Other lines that start with `# ` are comments, and stay as they are. `tests/it/demo.rs` creates the files and pages that the commands see. This needs Unix.

## License

[CC0 1.0](LICENSE): do anything with the code, without asking or giving credit. It covers only this repository. Dependencies have their own licenses.

This is a rewrite in Rust, not a translation or a copy, but the behavior and file formats follow these tools, whose source code was read as a reference:

| Tool                                                                                                                                                                                                                    | License              |
|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|----------------------|
| [online-judge-tools](https://github.com/online-judge-tools/oj), its [API client](https://github.com/online-judge-tools/api-client) and [verification-helper](https://github.com/online-judge-tools/verification-helper) | MIT, Kimiyuki Onaka  |
| [atcoder-cli](https://github.com/Tatamo/atcoder-cli)                                                                                                                                                                    | BSD-3-Clause, Tatamo |
| [aclogin](https://github.com/key-moon/aclogin)                                                                                                                                                                          | MIT, key-moon        |
| [acac-cli](https://github.com/RyosukeDTomita/acac-cli)                                                                                                                                                                  | MIT, Ryosuke D. Tomita |

Thanks to their authors.
