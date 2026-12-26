# toy-verify

Command line tools for competitive programming in one binary, without Python or Node.js: the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli) and [`aclogin`](https://github.com/key-moon/aclogin).

```sh
nix run github:toyboot4e/toy-verify -- help    # or `cargo install --path .`
```

| Judge | Samples | System cases | Submit |
|---|---|---|---|
| AtCoder | yes | no longer published | through the browser |
| yukicoder | yes | with an API key | yes |
| Aizu Online Judge | yes | yes | through the browser |
| Library Checker | yes | generated locally | through the browser |
| Codeforces and others | `listen` | no | no |

Written for Linux and macOS, but [tested only on macOS](#status).

## Solving problems

```sh
toy-verify login                      # paste a session cookie, for running contests
toy-verify new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && toy-verify test   # run ./a.out on the samples
toy-verify submit main.cpp
```

AtCoder accepts logins and submissions only from browsers. `submit` copies the code to the clipboard and opens the page to paste it.

For other judges:

```sh
toy-verify download https://yukicoder.me/problems/no/9000
toy-verify listen                     # receive samples from Competitive Companion
```

[Competitive Companion](https://github.com/jmerle/competitive-companion) is a browser extension that reads problems of Codeforces and many other judges.

To find a case that breaks a solution:

```sh
toy-verify generate-input 'python3 gen.py {seed}' -c ./naive --hack ./a.out
```

`contest.acc.json` and templates are compatible with `acc`. `toy-verify config-dir` shows where to put `templates/<name>/template.json` and `config.toml`:

```toml
template = "cpp"
task_choice = "all"                   # inquire, all, none, rest or next
contest_dirname_format = "{ContestID}"
task_dirname_format = "{tasklabel}"
test_dirname_format = "tests"
```

## Verifying a library

Name a file `*.test.*` and point it at a problem:

```cpp
// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "union_find.hpp"
```

```sh
toy-verify verify                     # every verification file
toy-verify verify a.test.cpp -j 4     # chosen files
```

Every run tests every file: dependencies are not tracked, so nothing is skipped as already verified. Documents are not generated either. Test cases are cached in `.verify-helper/cache`. AtCoder problems are tested only with samples.

| Attribute | Meaning |
|---|---|
| `PROBLEM <url>` | The problem to test against |
| `STANDALONE` | Only run the program and check its exit status |
| `ERROR <tolerance>` | Compare floating point numbers with this absolute or relative error |
| `TLE <seconds>` | Time limit |
| `MLE <megabytes>` | Memory limit |
| `IGNORE` | Skip the file |
| `IGNORE_IF_GCC`, `IGNORE_IF_CLANG` | Skip the file for that compiler |

`competitive-verifier:` works as well as `verification-helper:`. C++ files without any such comment can use `#define PROBLEM "<url>"` and so on instead.

yukicoder needs an API key: run `toy-verify login yukicoder` or set `$YUKICODER_TOKEN`.

C++, Go, Haskell, Java, Nim, Python, Ruby and Rust work out of the box. Rust files must be binaries or examples of a Cargo package. `.verify-helper/config.toml` changes how to run them and adds languages:

```toml
# The default is every one of g++ and clang++ in $PATH.
[[languages.cpp.environments]]
CXX = "g++"
CXXFLAGS = ["-std=c++20", "-O2"]

# Any other language, by file extension. `compile` is optional.
[languages.d]
compile = "dmd -of={tempdir}/a.out {path}"
execute = "{tempdir}/a.out"
```

Commands can use `{path}`, `{basedir}` and `{tempdir}`.

## Status

Not included:

- Bundling (`oj-bundle`)
- Generating documents (`oj-verify docs`)
- Tracking dependencies, to skip files that are already verified
- C# scripts (`.csx`)
- System test cases of AtCoder, which are no longer published
- Windows

Implemented but not tested against the real thing:

- Linux
- Submitting to yukicoder
- Downloading system test cases of yukicoder, which needs an API key
- Anything that needs a login, such as running contests of AtCoder

## Development

`nix develop` provides the tools. Run `just setup` once to install the Git hooks, and `just` to lint and test. `just test-live` accesses the judges, and `just mutants` looks for untested code.

## License

[CC0 1.0](LICENSE): do anything with the code, without asking or giving credit. It covers only this repository. Dependencies, test cases and problem statements have their own licenses.

This is a rewrite in Rust, not a translation or a copy, but the behavior and file formats follow these tools, whose source code was read as a reference:

| Tool | License |
|---|---|
| [online-judge-tools](https://github.com/online-judge-tools/oj), its [API client](https://github.com/online-judge-tools/api-client) and [verification-helper](https://github.com/online-judge-tools/verification-helper) | MIT, Kimiyuki Onaka |
| [atcoder-cli](https://github.com/Tatamo/atcoder-cli) | BSD-3-Clause, Tatamo |
| [aclogin](https://github.com/key-moon/aclogin) | MIT, key-moon |

Thanks to their authors.
