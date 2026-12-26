import type { Terminal } from "@xterm/xterm";

const HISTORY = 200;
/** Characters that take two columns. */
const WIDE =
  /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe6f\uff00-\uff60\uffe0-\uffe6]|\p{Emoji_Presentation}/u;

function width(text: string): number {
  // biome-ignore lint/suspicious/noControlCharactersInRegex: these are the colors of the prompt
  const plain = [...text.replace(/\x1b\[[\d;]*m/gu, "")];
  return plain.reduce((sum, c) => sum + (WIDE.test(c) ? 2 : 1), 0);
}

/** Lets the user edit a line at a prompt. */
export class Prompt {
  private readonly terminal: Terminal;
  private readonly submit: (line: string) => void;
  private readonly complete: (word: string) => string[];
  private readonly history: string[] = [];
  private position = 0;
  private title = "";
  private text: string[] = [];
  private cursor = 0;
  /** The row of the cursor from the start of the prompt. */
  private row = 0;
  private active = false;

  constructor(
    terminal: Terminal,
    submit: (line: string) => void,
    complete: (word: string) => string[],
  ) {
    this.terminal = terminal;
    this.submit = submit;
    this.complete = complete;
  }

  get isActive(): boolean {
    return this.active;
  }

  show(title: string): void {
    this.title = title;
    this.active = true;
    this.row = 0;
    this.set("");
  }

  /** Clears the screen, then replaces the line and submits it. */
  enter(line: string): void {
    this.press("\x0c");
    this.set(line);
    this.press("\r");
  }

  /** Takes keys or pasted text. */
  input(data: string): void {
    if (data.startsWith("\x1b")) {
      this.press(data);
      return;
    }
    for (const c of data.replace(/\r\n?/gu, "\n")) {
      // Lines after the first wait until its command ends, so they are dropped.
      if (!this.active) {
        return;
      }
      this.press(c === "\n" ? "\r" : c);
    }
  }

  private set(text: string): void {
    this.text = [...text];
    this.cursor = this.text.length;
    this.draw();
  }

  private draw(): void {
    const columns = this.terminal.cols;
    const text = this.title + this.text.join("");
    const end = width(text);
    const at = width(this.title + this.text.slice(0, this.cursor).join(""));
    const up = this.row > 0 ? `\x1b[${this.row}A` : "";
    // The terminal wraps only once there is another character.
    const wrap = end > 0 && end % columns === 0 ? "\r\n" : "";
    const [endRow, row, column] = [
      Math.floor(end / columns),
      Math.floor(at / columns),
      at % columns,
    ];
    const back = endRow > row ? `\x1b[${endRow - row}A` : "";
    const right = column > 0 ? `\x1b[${column}C` : "";
    this.terminal.write(`${up}\r\x1b[J${text}${wrap}${back}\r${right}`);
    this.row = row;
  }

  private recall(offset: number): void {
    const position = this.position + offset;
    if (position >= 0 && position <= this.history.length) {
      this.position = position;
      this.set(this.history[position] ?? "");
    }
  }

  private finish(line: string): void {
    this.cursor = this.text.length;
    this.draw();
    this.terminal.write("\r\n");
    this.active = false;
    if (line.trim() !== "" && this.history.at(-1) !== line) {
      this.history.push(line);
      this.history.splice(0, this.history.length - HISTORY);
    }
    this.position = this.history.length;
    this.submit(line);
  }

  private erase(from: number, to: number): void {
    this.text.splice(from, to - from);
    this.cursor = from;
    this.draw();
  }

  private move(cursor: number): void {
    this.cursor = Math.min(Math.max(cursor, 0), this.text.length);
    this.draw();
  }

  private fill(): void {
    const word =
      this.text
        .slice(0, this.cursor)
        .join("")
        .match(/[^\s'"<>|;&]*$/u)?.[0] ?? "";
    const found = this.complete(word);
    const [first = ""] = found;
    if (found.length === 0) {
      return;
    }
    let common = first;
    while (!found.every((name) => name.startsWith(common))) {
      common = common.slice(0, -1);
    }
    const isDone = found.length === 1 && !first.endsWith("/");
    const added = [...common.slice(word.length), ...(isDone ? [" "] : [])];
    if (added.length === 0) {
      this.terminal.write(`\r\n${found.join("  ")}\r\n`);
      this.row = 0;
    }
    this.text.splice(this.cursor, 0, ...added);
    this.move(this.cursor + added.length);
  }

  private press(key: string): void {
    const { cursor, text } = this;
    const wordStart = text
      .slice(0, cursor)
      .join("")
      .replace(/\S+\s*$/u, "");
    const actions: Record<string, () => void> = {
      "\r": () => this.finish(text.join("")),
      "\t": () => this.fill(),
      "\x7f": () => cursor > 0 && this.erase(cursor - 1, cursor),
      "\x1b[3~": () => cursor < text.length && this.erase(cursor, cursor + 1),
      "\x1b[A": () => this.recall(-1),
      "\x10": () => this.recall(-1),
      "\x1b[B": () => this.recall(1),
      "\x0e": () => this.recall(1),
      "\x1b[C": () => this.move(cursor + 1),
      "\x06": () => this.move(cursor + 1),
      "\x1b[D": () => this.move(cursor - 1),
      "\x02": () => this.move(cursor - 1),
      "\x1b[H": () => this.move(0),
      "\x01": () => this.move(0),
      "\x1b[F": () => this.move(text.length),
      "\x05": () => this.move(text.length),
      "\x15": () => this.erase(0, cursor),
      "\x17": () => this.erase([...wordStart].length, cursor),
      "\x0b": () => {
        text.splice(cursor);
        this.draw();
      },
      "\x0c": () => {
        this.terminal.write("\x1b[H\x1b[2J");
        this.row = 0;
        this.draw();
      },
      "\x03": () => {
        this.terminal.write("^C\r\n");
        this.row = 0;
        this.set("");
      },
    };
    const action = actions[key];
    if (action) {
      action();
    } else if (key >= " " && !key.startsWith("\x1b")) {
      text.splice(cursor, 0, key);
      this.move(cursor + 1);
    }
  }
}
