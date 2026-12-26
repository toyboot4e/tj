import type { FileTree } from "./files.ts";
import { createFiles, HOME } from "./fixtures.ts";
import { type Context, NotFound, type Result } from "./program.ts";
import { isPython, type Python } from "./python.ts";
import { Shell } from "./shell.ts";
import { runWasi } from "./wasi.ts";

const MILLISECONDS = 1000;
/** Commands that run no Python, so that they need not wait for it. */
const LIGHT = new Set(
  "ls cat head cd pwd echo mkdir touch cp mv rm clear help edit vi vim nvim nano emacs code".split(
    " ",
  ),
);
const LIGHT_TJ = new Set(
  "download d dl new n add a contest task tasks url format config-dir templates standings history session languages demo doctor help".split(
    " ",
  ),
);

export function needsPython(line: string): boolean {
  return line.split(/[|;&]+/u).some((part) => {
    const [program = "", command = "-"] = part.trim().split(/\s+/u);
    const isLight =
      program === "tj" ? command.startsWith("-") || LIGHT_TJ.has(command) : LIGHT.has(program);
    return program !== "" && !isLight;
  });
}

/** A machine in memory with `tj`, Python, a shell and files. */
export class System {
  readonly files: FileTree;
  readonly shell: Shell;
  python: Python | undefined;
  private readonly tj: WebAssembly.Module;

  constructor(tj: WebAssembly.Module, edit: (path: string) => void) {
    this.tj = tj;
    this.files = createFiles();
    const execute = (argv: string[], context: Context) => this.execute(argv, context);
    this.shell = new Shell({ files: this.files, execute, edit }, HOME, {
      BROWSER: "",
      CLICOLOR_FORCE: "1",
      HOME,
      PATH: "/bin",
      TJ_PAGES: "/pages",
      XDG_CACHE_HOME: `${HOME}/.cache`,
      XDG_CONFIG_HOME: `${HOME}/.config`,
      XDG_DATA_HOME: `${HOME}/.local/share`,
    });
  }

  private execute(argv: string[], context: Context): Result {
    const [program = "", ...args] = argv;
    if (program === "tj") {
      const now = String(Math.floor(Date.now() / MILLISECONDS));
      const env = { ...context.env, TJ_NOW: now };
      return runWasi(this.tj, argv, { ...context, env }, this.files, (inner, innerContext) =>
        this.shell.execute(inner, innerContext),
      );
    }
    if (isPython(program)) {
      if (!this.python) {
        throw new NotFound("Python is still loading");
      }
      return this.python.execute(args, context, this.files, HOME);
    }
    throw new NotFound("not available here, unlike python3");
  }
}
