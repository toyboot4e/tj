import {
  ConsoleStdout,
  Fd,
  File,
  Inode,
  OpenFile,
  PreopenDirectory,
  WASI,
  wasi,
} from "@bjorn3/browser_wasi_shim";
import type { FileTree } from "./files.ts";
import { type Context, concat, type Execute, type Result, Sink } from "./program.ts";

/** What `src/process/wasi.rs` sends. */
interface Request {
  argv: string[];
  env: [string, string][];
  dir: string;
  limit: number | null;
}

const NEWLINE = 10;
/** The exit status of Rust programs that panic, which trap here. */
const PANICKED = 101;

/** Runs the request that is written to it once someone reads. */
class SpawnFd extends Fd {
  private readonly request = new Sink();
  private response: Uint8Array | undefined;
  private position = 0;
  private readonly execute: Execute;
  private readonly env: Record<string, string>;

  constructor(execute: Execute, env: Record<string, string>) {
    super();
    this.execute = execute;
    this.env = env;
  }

  override fd_fdstat_get() {
    const fdstat = new wasi.Fdstat(wasi.FILETYPE_CHARACTER_DEVICE, 0);
    return { ret: wasi.ERRNO_SUCCESS, fdstat };
  }

  override fd_write(data: Uint8Array) {
    this.request.write(data);
    return { ret: wasi.ERRNO_SUCCESS, nwritten: data.length };
  }

  override fd_read(size: number) {
    this.response ??= this.run();
    const data = this.response.slice(this.position, this.position + size);
    this.position += data.length;
    return { ret: wasi.ERRNO_SUCCESS, data };
  }

  private run(): Uint8Array {
    const message = this.request.bytes();
    const end = message.indexOf(NEWLINE);
    const request: Request = JSON.parse(new TextDecoder().decode(message.subarray(0, end)));
    const [out, err] = [new Sink(), new Sink()];
    let result: Result = { status: 0 };
    let error: string | null = null;
    const start = performance.now();
    try {
      result = this.execute(request.argv, {
        dir: request.dir,
        env: { ...this.env, ...Object.fromEntries(request.env) },
        stdin: message.slice(end + 1),
        limit: request.limit ?? undefined,
        out: out.write,
        err: err.write,
      });
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
    const stdout = out.bytes();
    const header = {
      error,
      status: result.status,
      timed_out: result.timedOut ?? false,
      elapsed: result.elapsed ?? (performance.now() - start) / 1000,
      memory: result.memory ?? 0,
      stdout: stdout.length,
    };
    const line = new TextEncoder().encode(`${JSON.stringify(header)}\n`);
    return concat([line, stdout, err.bytes()]);
  }
}

class SpawnDevice extends Inode {
  private readonly open: () => Fd;

  constructor(open: () => Fd) {
    super();
    this.open = open;
  }

  override path_open() {
    return { ret: wasi.ERRNO_SUCCESS, fd_obj: this.open() };
  }

  override stat() {
    return new wasi.Filestat(this.ino, wasi.FILETYPE_CHARACTER_DEVICE, 0n);
  }
}

/** Runs a WASI program, which can run others through `/dev/spawn`. */
export function runWasi(
  module: WebAssembly.Module,
  argv: string[],
  context: Context,
  files: FileTree,
  execute: Execute,
): Result {
  const device = new SpawnDevice(() => new SpawnFd(execute, context.env));
  files.createDirectory("/dev").contents.set("spawn", device);
  const env = Object.entries({ ...context.env, PWD: context.dir });
  const instance = new WASI(
    argv,
    env.map(([key, value]) => `${key}=${value}`),
    [
      new OpenFile(new File(context.stdin)),
      new ConsoleStdout(context.out),
      new ConsoleStdout(context.err),
      new PreopenDirectory("/", files.root.contents),
    ],
    { debug: false },
  );
  try {
    const wasm = new WebAssembly.Instance(module, {
      wasi_snapshot_preview1: instance.wasiImport,
    });
    return { status: instance.start(wasm as Parameters<WASI["start"]>[0]) };
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) {
      return { status: PANICKED };
    }
    throw e;
  }
}
