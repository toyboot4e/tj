import { baseName, FileError, type FileTree, resolve } from "./files.ts";
import { type Context, NotFound, type Result, Sink } from "./program.ts";

export interface Host {
  files: FileTree;
  /** Runs what is neither a builtin nor a script. */
  execute: (argv: string[], context: Context) => Result;
  /** Opens a file for the user. */
  edit: (path: string) => void;
}

type Token = { operator: string } | { text: string; pattern: boolean };

interface Command {
  words: Token[];
  redirects: { operator: string; path: Token }[];
}

interface Io {
  stdin: Uint8Array;
  out: (data: Uint8Array) => void;
  err: (data: Uint8Array) => void;
  limit?: number;
}

type Builtin = (args: string[], io: Io) => number;

const OPERATORS = /^(&&|\|\||>>|[|;<>])/u;
const EDITORS = new Set(["edit", "vi", "vim", "nvim", "nano", "emacs", "code"]);
const USAGE = 2;
const MISSING = 127;
const HEAD = 10;

const HELP = `Commands besides tj and python3:
  ls cat head cd pwd echo mkdir touch cp mv rm clear help
  edit FILE   open a file in the editor
Also: pipes, <, >, >>, &&, ||, ;, quotes, $VARIABLES and *
Ctrl+C stops a program. Nothing leaves this page, and reloading it resets every file.
`;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** A small shell. Its commands run one after another, even in pipes. */
export class Shell {
  dir: string;
  readonly env: Record<string, string>;
  private status = 0;
  private readonly host: Host;
  private readonly builtins: Record<string, Builtin>;

  constructor(host: Host, dir: string, env: Record<string, string>) {
    this.host = host;
    this.dir = dir;
    this.env = env;
    this.builtins = this.createBuiltins();
  }

  /** Runs a line, and returns the exit status. */
  run(line: string, io: Io): number {
    let tokens: Token[];
    try {
      tokens = tokenize(line);
    } catch (e) {
      io.err(encoder.encode(`sh: ${message(e)}\n`));
      return USAGE;
    }
    let skipped = false;
    let start = 0;
    for (let i = 0; i <= tokens.length; i++) {
      const token = tokens[i];
      const operator = token && "operator" in token ? token.operator : undefined;
      if (token && !(operator && ["&&", "||", ";"].includes(operator))) {
        continue;
      }
      if (!skipped && i > start) {
        this.status = this.runPipe(tokens.slice(start, i), io);
      }
      skipped =
        (operator === "&&" && this.status !== 0) || (operator === "||" && this.status === 0);
      start = i + 1;
    }
    return this.status;
  }

  /** Runs a program as another one asks for it. */
  execute(argv: string[], context: Context): Result {
    const [program = "", ...args] = argv;
    if (baseName(program) === "sh" && args[0] === "-c") {
      const shell = new Shell(this.host, context.dir, { ...context.env });
      return { status: shell.run(args[1] ?? "", context) };
    }
    const { files } = this.host;
    if (program.includes("/")) {
      const path = resolve(context.dir, program);
      if (files.isFile(path) && !path.startsWith("/bin/")) {
        const [first = ""] = decoder.decode(files.read(path)).split("\n", 1);
        if (/^#!.*\bpython/u.test(first)) {
          return this.host.execute(["python3", program, ...args], context);
        }
        throw new NotFound("not a Python script that starts with #!");
      }
    }
    const builtin = this.builtins[program];
    if (builtin) {
      const shell = new Shell(this.host, context.dir, { ...context.env });
      return { status: shell.runBuiltin(program, args, context) };
    }
    return this.host.execute(argv, context);
  }

  private runBuiltin(name: string, args: string[], io: Io): number {
    try {
      return this.builtins[name]?.(args, io) ?? MISSING;
    } catch (e) {
      if (e instanceof FileError) {
        io.err(encoder.encode(`${name}: ${e.message}\n`));
        return 1;
      }
      throw e;
    }
  }

  private runPipe(tokens: Token[], io: Io): number {
    let commands: Command[];
    try {
      commands = parse(tokens);
    } catch (e) {
      io.err(encoder.encode(`sh: ${message(e)}\n`));
      return USAGE;
    }
    let { stdin } = io;
    let status = 0;
    for (const [i, command] of commands.entries()) {
      const pipe = i + 1 < commands.length ? new Sink() : undefined;
      status = this.runCommand(command, { ...io, stdin, out: pipe?.write ?? io.out }, !pipe);
      stdin = pipe?.bytes() ?? stdin;
    }
    return status;
  }

  private runCommand({ words, redirects }: Command, io: Io, isLast: boolean): number {
    const argv = words.flatMap((word) => this.expand(word));
    const { files } = this.host;
    const inner = { ...io };
    let file: { path: string; sink: Sink; old: Uint8Array } | undefined;
    try {
      for (const { operator, path } of redirects) {
        const target = resolve(this.dir, this.expand(path)[0] ?? "");
        if (operator === "<") {
          inner.stdin = files.read(target).slice();
          continue;
        }
        const old = operator === ">>" && files.isFile(target) ? files.read(target) : undefined;
        file = { path: target, sink: new Sink(), old: old ?? new Uint8Array() };
        file.sink.write(file.old);
        files.write(target, file.old);
        inner.out = file.sink.write;
      }
      const [name] = argv;
      if (name === undefined) {
        return 0;
      }
      if (this.builtins[name]) {
        return this.runBuiltin(name, argv.slice(1), inner);
      }
      // Colors are only for the terminal.
      const { CLICOLOR_FORCE: _, ...plain } = this.env;
      const env = file || !isLast ? plain : this.env;
      return this.execute(argv, { ...inner, dir: this.dir, env }).status;
    } catch (e) {
      if (e instanceof NotFound || e instanceof FileError) {
        io.err(encoder.encode(`sh: ${argv[0] ?? ""}: ${e.message}\n`));
        return MISSING;
      }
      throw e;
    } finally {
      if (file) {
        files.write(file.path, file.sink.bytes());
      }
    }
  }

  private expand(word: Token): string[] {
    if ("operator" in word) {
      return [];
    }
    const text = word.text.replace(/\0(\w+|\?)\0/gu, (_, name: string) =>
      name === "?" ? String(this.status) : (this.env[name] ?? ""),
    );
    if (!word.pattern) {
      return [text];
    }
    const slash = text.lastIndexOf("/");
    const prefix = text.slice(0, slash + 1);
    const dir = resolve(this.dir, prefix || ".");
    if (prefix.includes("*") || !this.host.files.isDirectory(dir)) {
      return [text];
    }
    const parts = text.slice(slash + 1).split("*");
    const escaped = parts.map((part) => part.replace(/[.+?^${}()|[\]\\]/gu, "\\$&"));
    const pattern = new RegExp(`^${escaped.join(".*")}$`);
    const names = this.host.files.list(dir).map((name) => name.replace(/\/$/u, ""));
    const found = names.filter((name) => pattern.test(name) && !name.startsWith("."));
    return found.length > 0 ? found.map((name) => prefix + name) : [text];
  }

  private createBuiltins(): Record<string, Builtin> {
    const { files, edit } = this.host;
    const path = (name: string) => resolve(this.dir, name);
    const print = (io: Io, text: string) => {
      io.out(encoder.encode(text));
      return 0;
    };
    const operands = (args: string[]) => args.filter((arg) => !arg.startsWith("-"));
    const cat: Builtin = (args, io) => {
      if (args.length === 0) {
        io.out(io.stdin);
      }
      for (const name of args) {
        io.out(files.read(path(name)));
      }
      return 0;
    };
    const copy = (args: string[], isMove: boolean) => {
      const names = operands(args);
      const target = path(names.pop() ?? "");
      if (names.length === 0) {
        throw new FileError("needs a source and a target");
      }
      for (const name of names) {
        const source = path(name);
        const to = files.isDirectory(target) ? resolve(target, baseName(source)) : target;
        if (to === source || to.startsWith(`${source}/`)) {
          throw new FileError(`${name}: cannot go into itself`);
        }
        if (files.isDirectory(source)) {
          files.createDirectory(to);
          for (const [child, data] of files.snapshot(source)) {
            files.restore(new Map([[to + child.slice(source.length), data]]));
          }
        } else {
          files.write(to, files.read(source).slice());
        }
        if (isMove) {
          files.remove(source);
        }
      }
      return 0;
    };
    const editor: Builtin = ([name], _io) => {
      if (!name) {
        throw new FileError("needs a file");
      }
      if (!files.isFile(path(name))) {
        files.write(path(name), new Uint8Array());
      }
      edit(path(name));
      return 0;
    };
    const builtins: Record<string, Builtin> = {
      cat,
      cd: ([name = this.env.HOME ?? "/"]) => {
        files.list(path(name));
        this.dir = path(name);
        return 0;
      },
      clear: (_, io) => print(io, "\x1b[H\x1b[2J\x1b[3J"),
      cp: (args) => copy(args, false),
      echo: (args, io) => print(io, `${args.join(" ")}\n`),
      head: (args, io) => {
        const option = args[0]?.match(/^-(?:n)?(\d+)?$/u);
        const count = option ? Number(option[1] ?? args[1]) : HEAD;
        const used = option?.[1] ? 1 : 2;
        const name = args[option ? used : 0];
        const data = name ? files.read(path(name)) : io.stdin;
        const lines = decoder.decode(data).split(/(?<=\n)/u);
        return print(io, lines.slice(0, count).join(""));
      },
      help: (_, io) => print(io, HELP),
      ls: (args, io) => {
        const hasHidden = args.some((arg) => /^-\w*a/u.test(arg));
        const names = operands(args);
        for (const name of names.length > 0 ? names : ["."]) {
          if (files.isFile(path(name))) {
            print(io, `${name}\n`);
            continue;
          }
          const title = names.length > 1 ? `${name}:\n` : "";
          const shown = files.list(path(name)).filter((n) => hasHidden || !n.startsWith("."));
          print(io, title + shown.map((n) => `${n}\n`).join(""));
        }
        return 0;
      },
      mkdir: (args) => {
        for (const name of operands(args)) {
          files.createDirectory(path(name));
        }
        return 0;
      },
      mv: (args) => copy(args, true),
      pwd: (_, io) => print(io, `${this.dir}\n`),
      rm: (args) => {
        const isRecursive = args.some((arg) => /^-\w*r/iu.test(arg));
        const isForced = args.some((arg) => /^-\w*f/u.test(arg));
        for (const name of operands(args)) {
          if (files.isDirectory(path(name)) && !isRecursive) {
            throw new FileError(`${name}: is a directory`);
          }
          if (files.find(path(name)) || !isForced) {
            files.remove(path(name));
          }
        }
        // The shell must be somewhere.
        while (!files.isDirectory(this.dir)) {
          this.dir = resolve(this.dir, "..");
        }
        return 0;
      },
      touch: (args) => {
        for (const name of args) {
          if (!files.find(path(name))) {
            files.write(path(name), new Uint8Array());
          }
        }
        return 0;
      },
      true: () => 0,
      false: () => 1,
    };
    for (const name of EDITORS) {
      builtins[name] = editor;
    }
    return builtins;
  }
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Splits a line into words and operators. Variables become `\0NAME\0`. */
function tokenize(line: string): Token[] {
  const tokens: Token[] = [];
  let word: { text: string; pattern: boolean } | undefined;
  let quote = "";
  let i = 0;
  const add = (text: string) => {
    word ??= { text: "", pattern: false };
    word.text += text;
  };
  const end = () => {
    if (word) {
      tokens.push(word);
    }
    word = undefined;
  };
  while (i < line.length) {
    const rest = line.slice(i);
    const c = line.charAt(i);
    const variable = quote === "'" ? null : rest.match(/^\$(?:\{(\w+)\}|(\w+|\?))/u);
    const operator = quote ? null : rest.match(OPERATORS);
    if (variable) {
      add(`\0${variable[1] ?? variable[2]}\0`);
      i += variable[0].length;
      continue;
    }
    if (operator) {
      end();
      tokens.push({ operator: operator[0] });
      i += operator[0].length;
      continue;
    }
    i++;
    if (quote) {
      if (c === quote) {
        quote = "";
      } else if (c === "\\" && quote === '"' && /["\\$]/u.test(line.charAt(i))) {
        add(line.charAt(i++));
      } else {
        add(c);
      }
    } else if (c === "'" || c === '"') {
      quote = c;
      add("");
    } else if (c === "\\") {
      add(line.charAt(i++));
    } else if (/\s/u.test(c)) {
      end();
    } else if (c === "#" && !word) {
      break;
    } else if (c === "~" && !word && /^~(\/|\s|$)/u.test(rest)) {
      add("\0HOME\0");
    } else {
      add(c);
      if (c === "*" && word) {
        word.pattern = true;
      }
    }
  }
  if (quote) {
    throw new Error("unbalanced quotes");
  }
  end();
  return tokens;
}

/** Splits a pipe into commands. */
function parse(tokens: Token[]): Command[] {
  const commands: Command[] = [{ words: [], redirects: [] }];
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i];
    const command = commands.at(-1);
    if (!(token && command)) {
      break;
    }
    if (!("operator" in token)) {
      command.words.push(token);
    } else if (token.operator === "|") {
      if (command.words.length === 0) {
        throw new Error("a command is missing before |");
      }
      commands.push({ words: [], redirects: [] });
    } else {
      const target = tokens[++i];
      if (!target || "operator" in target) {
        throw new Error(`a file is missing after ${token.operator}`);
      }
      command.redirects.push({ operator: token.operator, path: target });
    }
  }
  if (commands.length > 1 && commands.at(-1)?.words.length === 0) {
    throw new Error("a command is missing after |");
  }
  return commands;
}
