import type { PyodideInterface } from "pyodide";
import { baseName, type FileTree, resolve } from "./files.ts";
import type { Context, Result } from "./program.ts";
import RUNNER from "./runner.py" with { type: "text" };

const SIGINT = 2;
/** How long programs get to stop before the next interrupt, as they can catch it. */
const GRACE = 50;

type Run = (argv: string[], env: string, dir: string) => number;

/** Asks Python to stop once the time is over. Python looks at it again and again. */
class Deadline {
  private time = Number.POSITIVE_INFINITY;
  expired = false;

  start(limit: number | undefined): void {
    this.expired = false;
    this.time = limit === undefined ? Number.POSITIVE_INFINITY : performance.now() + limit * 1000;
  }

  stop(): void {
    this.time = Number.POSITIVE_INFINITY;
  }

  get 0(): number {
    const now = performance.now();
    if (now < this.time) {
      return 0;
    }
    this.expired = true;
    this.time = now + GRACE;
    return SIGINT;
  }

  set 0(_: number) {
    // Python resets the signal, which happens by itself here.
  }
}

/** CPython in WASM. Every program shares it, but gets its own modules and streams. */
export class Python {
  private readonly pyodide: PyodideInterface;
  private readonly run: Run;
  private readonly deadline = new Deadline();

  constructor(pyodide: PyodideInterface) {
    this.pyodide = pyodide;
    this.run = pyodide.runPython(RUNNER) as Run;
    pyodide.setInterruptBuffer(this.deadline as unknown as Uint8Array);
  }

  /** Runs `python ARGS...` with the files under the root directory, and copies changes back. */
  execute(args: string[], context: Context, files: FileTree, root: string): Result {
    const { FS } = this.pyodide;
    this.clear(root);
    FS.mkdirTree(root);
    const before = files.snapshot(root);
    for (const [path, data] of before) {
      if (path.endsWith("/")) {
        FS.mkdirTree(path);
      } else {
        FS.writeFile(path, data);
      }
    }
    let position = 0;
    this.pyodide.setStdin({
      read: (buffer) => {
        const data = context.stdin.subarray(position, position + buffer.length);
        buffer.set(data);
        position += data.length;
        return data.length;
      },
    });
    const writer = (write: (data: Uint8Array) => void) => ({
      write: (buffer: Uint8Array) => {
        write(buffer);
        return buffer.length;
      },
    });
    this.pyodide.setStdout(writer(context.out));
    // Elsewhere, `tj` kills slow programs, so they print no traceback of the interrupt.
    const error = (data: Uint8Array) => {
      if (!this.deadline.expired) {
        context.err(data);
      }
    };
    this.pyodide.setStderr(writer(error));

    this.deadline.start(context.limit);
    const start = performance.now();
    let status = 1;
    try {
      status = this.run(args, JSON.stringify(context.env), context.dir);
    } finally {
      this.deadline.stop();
    }
    const elapsed = (performance.now() - start) / 1000;
    this.copyBack(files, root, before);
    const timedOut = this.deadline.expired;
    const memory = (this.pyodide as unknown as { _module: { HEAP8: Int8Array } })._module.HEAP8
      .length;
    return { status, timedOut, elapsed, memory };
  }

  private entries(dir: string): string[] {
    const { FS } = this.pyodide;
    const names: string[] = FS.readdir(dir);
    return names
      .filter((name) => name !== "." && name !== "..")
      .map((name) => resolve(dir, name))
      .flatMap((path) =>
        FS.isDir(FS.stat(path).mode) ? [`${path}/`, ...this.entries(path)] : [path],
      );
  }

  private clear(root: string): void {
    const { FS } = this.pyodide;
    FS.chdir("/");
    if (!FS.analyzePath(root).exists) {
      return;
    }
    for (const path of this.entries(root).reverse()) {
      if (path.endsWith("/")) {
        FS.rmdir(path.slice(0, -1));
      } else {
        FS.unlink(path);
      }
    }
  }

  private copyBack(files: FileTree, root: string, before: Map<string, Uint8Array>): void {
    const { FS } = this.pyodide;
    const after = new Set(this.entries(root));
    for (const path of after) {
      if (path.endsWith("/")) {
        files.createDirectory(path);
        continue;
      }
      const data: Uint8Array = FS.readFile(path);
      const old = before.get(path);
      if (old?.length !== data.length || old.some((byte, i) => byte !== data[i])) {
        files.write(path, data);
      }
    }
    for (const path of before.keys()) {
      const plain = path.replace(/\/$/u, "");
      if (!after.has(path) && files.find(plain)) {
        files.remove(plain);
      }
    }
  }
}

export function isPython(program: string): boolean {
  return /^python(3(\.\d+)?)?$/u.test(baseName(program));
}
