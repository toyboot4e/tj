# tj

Command line tools for competitive programming in one binary. Targets the features of [`oj`](https://github.com/online-judge-tools/oj), [`oj-verify`](https://github.com/online-judge-tools/verification-helper), [`acc`](https://github.com/Tatamo/atcoder-cli) and [`aclogin`](https://github.com/key-moon/aclogin).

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

## Supported online judges

| Judge                 | Samples  | System cases        | Submit              |
|-----------------------|----------|---------------------|---------------------|
| AtCoder               | yes      | no longer published | through the browser |
| yukicoder             | yes      | with an API key     | yes                 |
| Aizu Online Judge     | yes      | yes                 | through the browser |
| Library Checker       | yes      | generated locally   | through the browser |
| Codeforces            | `listen` | not published       | through the browser |
| Others                | `listen` | no                  | no                  |

Implemented but not tested against the real thing:

- Linux
- Submitting to yukicoder and Codeforces
- `listen` with the real extension
- Downloading system test cases of yukicoder, which needs an API key
- Anything that needs a login, such as running contests of AtCoder

Written for Linux and macOS, but tested only on macOS.

## Solving problems

```sh
tj login                      # paste a session cookie, for running contests
tj new abc300                 # create a directory with samples for each task
cd abc300/a
g++ -O2 main.cpp && tj test   # run ./a.out on the samples
tj submit main.cpp
```

AtCoder accepts logins and submissions only from browsers. `submit` copies the code to the clipboard and opens the page to paste it.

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

With `codeforces_handle = "<your handle>"` in `config.toml`, `submit` waits for the verdict. `tj watch [handle]` shows the verdict on the latest submission.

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

Every run tests every file: dependencies are not tracked, so nothing is skipped as already verified. Documents are not generated either. Test cases are cached in `.verify-helper/cache`. AtCoder problems are tested only with samples.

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

## Development

`nix develop` provides the tools. With [nix-direnv](https://github.com/nix-community/nix-direnv), run `direnv allow` once to load them whenever you enter the directory. Run `just setup` once to install the Git hooks, and `just` to lint and test. `just test-live` accesses the judges, and `just mutants` looks for untested code.

## License

[CC0 1.0](LICENSE): do anything with the code, without asking or giving credit. It covers only this repository. Dependencies, test cases and problem statements have their own licenses.

This is a rewrite in Rust, not a translation or a copy, but the behavior and file formats follow these tools, whose source code was read as a reference:

| Tool                                                                                                                                                                                                                    | License              |
|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|----------------------|
| [online-judge-tools](https://github.com/online-judge-tools/oj), its [API client](https://github.com/online-judge-tools/api-client) and [verification-helper](https://github.com/online-judge-tools/verification-helper) | MIT, Kimiyuki Onaka  |
| [atcoder-cli](https://github.com/Tatamo/atcoder-cli)                                                                                                                                                                    | BSD-3-Clause, Tatamo |
| [aclogin](https://github.com/key-moon/aclogin)                                                                                                                                                                          | MIT, key-moon        |

Thanks to their authors.
