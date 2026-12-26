# toy-verify

Verifies competitive programming libraries against online judges. A reimplementation of the `oj-verify run` command from [verification-helper](https://github.com/online-judge-tools/verification-helper) in Rust.

It downloads the system test cases of a problem, builds your solution and runs it on them, using [`oj`](https://github.com/online-judge-tools/oj) for both downloading and judging.

## Usage

Name a file `*.test.*` and point it at a problem:

```cpp
// verification-helper: PROBLEM https://judge.yosupo.jp/problem/unionfind
#include "union_find.hpp"
```

```sh
nix run github:toyboot4e/toy-verify -- run                     # every *.test.* file
nix run github:toyboot4e/toy-verify -- run a.test.cpp -j 4     # chosen files
```

Without Nix, install `oj` yourself (`pip install online-judge-tools`) and run `cargo install --path .`.

Every run tests every file: dependencies are not tracked, so nothing is skipped as already verified. Test cases are cached in `.verify-helper/cache`.

| Attribute | Meaning |
|---|---|
| `PROBLEM <url>` | The problem to test against |
| `ERROR <tolerance>` | Compare floating point numbers with this absolute or relative error |
| `IGNORE` | Skip the file |
| `IGNORE_IF_GCC`, `IGNORE_IF_CLANG` | Skip the file for that compiler |

C++ files without any such comment can use `#define PROBLEM "<url>"` and so on instead.

AtCoder needs `$DROPBOX_TOKEN` and yukicoder needs `$YUKICODER_TOKEN`.

## Configuration

`.verify-helper/config.toml`:

```toml
# C++ is built in. The default is every one of g++ and clang++ in $PATH.
[[languages.cpp.environments]]
CXX = "g++"
CXXFLAGS = ["-std=c++20", "-O2"]

# Any other language, by file extension. `compile` is optional.
[languages.rs]
compile = "rustc -O -o {tempdir}/a.out {path}"
execute = "{tempdir}/a.out"
```

Commands can use `{path}`, `{basedir}` and `{tempdir}`.

## Development

`nix develop` provides the tools. Run `just setup` once to install the Git hooks, and `just` to lint and test.
