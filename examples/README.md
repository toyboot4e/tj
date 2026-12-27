# Examples

| Path | Content |
|---|---|
| `library` | A small C++ library, whose files all pass |
| `failing` | Solutions that get WA, TLE and CE, to see how failures look |

`tj verify` looks for files, `.verify-helper/config.toml` and included headers from the current directory, so run it in each of them.

## `library`

The first run downloads the problems of Library Checker and generates their test cases. [`tools`](../tools) measures the speed of `tj` and `oj-verify` on it.

```sh
cd examples/library
tj verify                           # every file
tj verify verify/aplusb.test.cpp    # one file
```

## `failing`

It has its own test cases in `cases`, so it needs no network. `tj verify` fails here on purpose.

```sh
cd examples/failing
tj verify                           # every failure
tj verify -i                        # browse them
tj verify wrong_answer.test.cpp     # only WA
tj verify time_limit_exceeded.test.cpp
tj verify compile_error.test.cpp
```
