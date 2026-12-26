# A page to try `tj`

`tj` in the browser, with files, a small shell and Python. Nothing is sent to any judge, and the page is only static files.

```sh
just        # builds dist and tests it
just serve  # builds dist and shows it
```

The shell of the repository, which nix-direnv loads here too, is enough. `just` takes Rust for WASI and resvg from `flake.nix` by itself.

## Deployment

CI deploys each push to `main` that passes everything else, as the Worker `tj-website` of Cloudflare. It takes these from the settings of the repository on GitHub:

- The secret `CLOUDFLARE_API_TOKEN`, which can edit Workers
- The secret `CLOUDFLARE_ACCOUNT_ID`
- The variable `SITE_URL`, the address of the page. Previews of links show no image without it.

To deploy by hand, run `SITE_URL=https://... just` and `just deploy`.

## How it works

- `tj.wasm` is `src/testing/offline.rs` for WASI. It takes pages from `/pages` in memory, which `src/fixtures.ts` creates.
- WASI has no processes, so `src/process/wasi.rs` writes each command to `/dev/spawn`. `src/wasi.ts` runs it, and returns its output and status.
- Python is Pyodide, which is CPython. Every program shares the interpreter, so the memory that `tj` shows is that of all of Python.
- Everything runs in one worker. Ctrl+C replaces the worker, and drops what the command changed.

## What doesn't work

- Other languages, `tj test-reactive`, and what needs keys while it runs, such as `tj test -i` and prompts. The page shows parts of `demo/*.ansi` for these.
- Time limits while Python is inside a single long call, such as `sum(range(10**11))`. Ctrl+C still works.
