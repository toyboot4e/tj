# Tools

Programs for the development of `tj`. Most of them compare it with [`oj`](https://github.com/online-judge-tools/oj) and [`oj-verify`](https://github.com/online-judge-tools/verification-helper).

| Path | Content |
|---|---|
| `compare` | Compares `tj verify` with `oj-verify` on real libraries |
| `compare-configs` | Compares how `tj verify` and `oj-verify` treat random config files and sources |
| `compare-outputs` | Compares `tj test` with `oj test` on random outputs |
| `etiquette.rs` | Prints the etiquette section of the main README |
| `update` | Reports and updates outdated dependencies and tools |

`nix develop` in this directory provides both tools and everything else that the recipes need.

```sh
just verify                      # verify the library in `examples/library` with both tools
just bench                       # measure the time of both tools
just compare                     # every library
just compare detect drken1215    # one step, on chosen libraries
just compare-configs             # `--seed` tries the same cases again
just compare-outputs
```

## Comparing on random projects

`just compare-configs` generates small projects with a config file and sources in several languages. For each file that `oj-verify` can verify, both tools must agree on whether it is found, its attributes, the environments, and the commands to compile and run it. `tj` must also know every dependency that `oj-verify` knows. The commands aren't run.

`compare-configs/compare.py` lists what differs on purpose. Rust, C# and the deprecated `$CXX` and `$CXXFLAGS` aren't covered.

## Comparing on real libraries

`just compare` has two steps:

- `detect` compares the problem and the tolerance found in every verification file.
- `verify` runs some of the files with both tools and compares whether they pass.

It fails if there are any differences. Libraries and logs are kept in `target/compare`.

To add a library, edit [`compare/libraries.toml`](compare/libraries.toml):

```toml
[libraries.name]
url = "https://github.com/user/library"
rev = "<commit hash>"
include = ["Graph"]              # optional: directories to pass with -I
verify = ["test/a.test.cpp"]     # optional: files to run
```
