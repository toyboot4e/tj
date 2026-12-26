# tj

Command line tools for competitive programming in one binary. Targets the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli) and [`aclogin`](https://github.com/key-moon/aclogin). Also creates contest directories for Codeforces, and shows submission results for AtCoder and Codeforces.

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
  download         Download the test cases of a problem [aliases: d, dl]
  listen           Receive samples from the Competitive Companion browser extension
  test             Run a solution against test cases [alias: t]
  test-reactive    Connect a solution to an interactive judge [alias: t/i]
  generate-input   Generate random inputs, or look for one that breaks a solution [alias: g/i]
  generate-output  Generate the missing outputs with a reference solution [alias: g/o]
  submit           Submit a solution [alias: s]
  watch            Wait for the verdict on the latest submission to AtCoder or Codeforces [alias: w]
  login            Save a session cookie (AtCoder) or an API key (yukicoder)
  logout           Delete saved credentials
  session          Check whether the saved credentials work
  new              Create a directory for a contest of AtCoder or Codeforces [alias: n]
  add              Add tasks to the current contest directory [alias: a]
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

### Windows

`tj` runs natively, and C++ needs `g++` or `clang++` from [MinGW-w64](https://www.mingw-w64.org/). The differences are:

- `tj test` runs `./a.exe` by default, as that is what `g++` creates.
- `\` separates paths in commands instead of escaping characters. Quotes work as on other systems.
- `cmd` in `template.json` runs in `cmd.exe`, so write `%TASK_ID%` instead of `$TASK_ID`.
- The stack is 256 MB for C++ programs that `tj verify` builds with the default flags. For others, pass `-Wl,--stack=0x10000000` to `g++`, or set the linker option for Rust in `.cargo/config.toml`.

## Solving problems

```sh
tj login                      # paste a session cookie, for running contests
tj new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && tj test   # run ./a.out on the samples
tj submit main.cpp
tj watch                      # wait for the verdict
```

AtCoder accepts logins and submissions only from browsers. `submit` copies the code to the clipboard and opens the page to paste it. After pasting, `watch` waits for the verdict on your latest submission to the contest. Outside of its directory, use `tj watch -c abc300`.

For yukicoder, Aizu Online Judge and Library Checker, download samples by URL:

```sh
tj download https://yukicoder.me/problems/no/9000
```

To find a case that breaks a solution:

```sh
tj generate-input 'python3 gen.py {seed}' -c ./naive --hack ./a.out
```

`contest.acc.json` and templates are compatible with `acc`. `tj config-dir` shows where to put `templates/<name>/template.json` and `config.toml`:

```toml
template = "cpp"
task_choice = "all"                   # inquire, all, none, rest or next
contest_dirname_format = "{ContestID}"
task_dirname_format = "{tasklabel}"
test_dirname_format = "tests"
```

### Codeforces and other judges

Codeforces shows problems only to browsers, so `tj listen` receives the samples from [Competitive Companion](https://github.com/jmerle/competitive-companion), a browser extension that supports many other judges too.

```sh
tj new 1900                   # create a directory for each problem
cd 1900
tj listen                     # then click the extension on the contest page
cd a
g++ -O2 main.cpp && tj test
tj submit main.cpp            # paste the code in the browser
```

`listen` stops when all the problems have arrived. Outside of a contest directory, it saves samples to `<problem name>/test`. Use it that way for gyms, as `new` does not support them.

With `codeforces_handle = "<your handle>"` in `config.toml`, `submit` waits for the verdict. `tj watch [handle]` shows the verdict on the latest submission. In the directory of an AtCoder contest, it needs the handle.

## Verifying a library

Name a file `*.test.*` and point it at a problem:

```cpp
// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "union_find.hpp"
```

```sh
tj verify                     # every verification file
tj verify a.test.cpp          # chosen files
tj verify -j 4                # up to 4 programs at the same time
```

Files that passed are skipped until they, their dependencies, the compiler options or `--tle` change. `--force` tests them anyway. The compiler tells the dependencies of C++ files. For other languages, every file of the same language counts as a dependency, unless `list_dependencies` is configured. Data files and new versions of compilers may go unnoticed.

Documents are not generated. Test cases and records of what passed are in `.verify-helper/cache`, so keep that directory between runs on CI. AtCoder problems are tested only with samples.

### Speed

Verifying seven files of [maspypy/library](https://github.com/maspypy/library) (130 test cases, already downloaded):

| | `oj-verify` | `tj verify` |
|---|---|---|
| `-j 1` | 18.1 s | 14.8 s |
| `-j 4` | 12.8 s | 4.9 s |
| Nothing changed | 0.3 s | under 0.1 s |

Medians of three runs on an Apple silicon Mac with 10 cores. The programs were built for x86-64 and ran under Rosetta, and the library was patched slightly to build there, so expect other numbers elsewhere.

- `-j` runs files in parallel, not only the test cases of one file.
- Everything runs in one process. `oj-verify` starts `oj` for every file, and the test case generator of Library Checker too, even if the cases are cached.
- To find unchanged files, `tj` compares hashes of their content. `oj-verify` runs the compiler to list the dependencies again.

| Attribute                          | Meaning                                                             |
|------------------------------------|---------------------------------------------------------------------|
| `PROBLEM <url>`                    | The problem to test against                                         |
| `STANDALONE`                       | Only run the program and check its exit status                      |
| `ERROR <tolerance>`                | Compare floating point numbers with this absolute or relative error |
| `TLE <seconds>`                    | Time limit                                                          |
| `MLE <megabytes>`                  | Memory limit                                                        |
| `IGNORE`                           | Skip the file                                                       |
| `IGNORE_IF_GCC`, `IGNORE_IF_CLANG` | Skip the file for that compiler                                     |

`competitive-verifier:` works as well as `verification-helper:`. C++ files without any such comment can use `#define PROBLEM "<url>"` and so on instead.

yukicoder needs an API key: run `tj login yukicoder` or set `$YUKICODER_TOKEN`.

C++, Go, Haskell, Java, Nim, Python, Ruby and Rust work out of the box. Rust files must be binaries or examples of a Cargo package. The package of a Java class must match its directory, except in `.test.java` files, which run on their own. `.verify-helper/config.toml` changes how to run them and adds languages:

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

## Files

`$XDG_CONFIG_HOME` defaults to `~/.config`, `$XDG_DATA_HOME` to `~/.local/share` and `$XDG_CACHE_HOME` to `~/.cache`, where `~` is the home directory. The defaults also replace relative paths. Other paths are relative to the directory where `tj` runs, unless the table says otherwise.

<!-- `> awk -F '"' 'BEGIN { print "| Path | Content |\n|---|---|" } /^\/\/\/ / { doc = substr($0, 5) } /^pub const / { printf "| \140%s\140 | %s |\n", $2, doc }' src/paths.rs` -->

<!-- BEGIN mdsh -->
| Path | Content |
|---|---|
| `$XDG_CONFIG_HOME/tj/config.toml` | Settings for contests and submission |
| `$XDG_CONFIG_HOME/tj/templates` | Templates, each in a directory with its name |
| `$XDG_DATA_HOME/tj/session.json` | Saved credentials |
| `$XDG_CACHE_HOME/tj/library-checker-problems` | Clone of the Library Checker problems, to generate test cases |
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
| Others | 1s |

- While waiting for a verdict, `tj` checks every 5s on AtCoder and every 3s on Codeforces, for up to 30 minutes.
- The User-Agent is `tj/0.1.0 (+https://github.com/toyboot4e/tj)`.
<!-- END mdsh -->

## Status

Not included:

- Bundling (`oj-bundle`)
- Generating documents (`oj-verify docs`)
- C# scripts (`.csx`)
- System test cases of AtCoder, which are no longer published

## Development

`nix develop` provides the tools. With [nix-direnv](https://github.com/nix-community/nix-direnv), run `direnv allow` once to load them whenever you enter the directory. Run `just setup` once to install the Git hooks, and `just` to lint and test. `just test-live` accesses the judges, `just test-system` needs Python, Ruby, Go, Java and GitHub, and overwrites the clipboard, and `just mutants` looks for untested code.

On Windows, `just test` needs only Rust and a C++ compiler. The linters of `just check` come from Nix, so run them in WSL.

## License

[CC0 1.0](LICENSE): do anything with the code, without asking or giving credit. It covers only this repository. Dependencies, test cases and problem statements have their own licenses.

This is a rewrite in Rust, not a translation or a copy, but the behavior and file formats follow these tools, whose source code was read as a reference:

| Tool                                                                                                                                                                                                                    | License              |
|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|----------------------|
| [online-judge-tools](https://github.com/online-judge-tools/oj), its [API client](https://github.com/online-judge-tools/api-client) and [verification-helper](https://github.com/online-judge-tools/verification-helper) | MIT, Kimiyuki Onaka  |
| [atcoder-cli](https://github.com/Tatamo/atcoder-cli)                                                                                                                                                                    | BSD-3-Clause, Tatamo |
| [aclogin](https://github.com/key-moon/aclogin)                                                                                                                                                                          | MIT, key-moon        |

Thanks to their authors.
