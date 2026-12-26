import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { Terminal } from "@xterm/xterm";
import { byText, resolve, type Snapshot } from "./files.ts";
import { HOME } from "./fixtures.ts";
import type { FromWorker, ToWorker } from "./messages.ts";
import { Prompt } from "./prompt.ts";

const PROGRAMS = ["tj", "python3", "ls", "cat", "cd", "edit", "help", "mkdir", "clear"];
const WELCOME = `\x1b[1mtj\x1b[0m runs in this page, on files in its memory. Nothing is sent to any judge.
Click a command on the side, or type \x1b[1;36mhelp\x1b[0m.

`;

function element<T extends HTMLElement>(id: string): T {
  const found = document.querySelector<T>(`#${id}`);
  if (!found) {
    throw new Error(`#${id} is missing`);
  }
  return found;
}

const editor = element<HTMLTextAreaElement>("editor");
const title = element("title");
const dialog = element<HTMLDialogElement>("dialog");
const status = element("status");

let files: Snapshot = new Map();
let dir = HOME;
/** The file to edit once the command ends, and then until the editor closes. */
let edited: string | undefined;
let worker: Worker;

const terminal = new Terminal({
  // The widths of Unicode 11 need it.
  allowProposedApi: true,
  convertEol: true,
  cursorBlink: true,
  fontFamily: "ui-monospace, Menlo, Consolas, monospace",
  fontSize: 14,
  // What a cleared screen had can still be read by scrolling up.
  scrollOnEraseInDisplay: true,
  theme: { background: "#16181d", foreground: "#d8dbe2" },
});
const fit = new FitAddon();
terminal.loadAddon(fit);
// By default, emoji take one column.
terminal.loadAddon(new Unicode11Addon());
terminal.unicode.activeVersion = "11";
terminal.open(element("terminal"));
fit.fit();
new ResizeObserver(() => fit.fit()).observe(element("terminal"));

function send(message: ToWorker): void {
  worker.postMessage(message);
}

function short(path: string): string {
  return path === HOME || path.startsWith(`${HOME}/`) ? `~${path.slice(HOME.length)}` : path;
}

function complete(word: string): string[] {
  const slash = word.lastIndexOf("/") + 1;
  const prefix = word.slice(0, slash);
  const parent = resolve(prefix.startsWith("~/") ? HOME : dir, prefix.replace(/^~\//u, "") || ".");
  const names = new Set<string>();
  for (const path of files.keys()) {
    if (path.startsWith(`${parent}/`)) {
      const name = path.slice(parent.length + 1).match(/^[^/]+\/?/u)?.[0];
      if (name?.startsWith(word.slice(slash)) && (word.length > slash || !name.startsWith("."))) {
        names.add(prefix + name);
      }
    }
  }
  const programs = slash === 0 && word !== "" ? PROGRAMS.filter((p) => p.startsWith(word)) : [];
  return [...new Set([...programs, ...names])].sort(byText);
}

const prompt = new Prompt(
  terminal,
  (line) => {
    send({ type: "run", line });
  },
  complete,
);

function showPrompt(): void {
  status.textContent = "";
  prompt.show(`\x1b[1;34m${short(dir)}\x1b[0m $ `);
}

/** Lets the user edit a file over the terminal. Every change is saved at once. */
function openEditor(path: string): void {
  title.textContent = short(path);
  editor.value = new TextDecoder().decode(files.get(path));
  editor.setSelectionRange(0, 0);
  dialog.showModal();
  editor.focus();
}

function receive({ data }: MessageEvent<FromWorker>): void {
  switch (data.type) {
    case "output":
      terminal.write(data.data);
      break;
    case "waiting":
      status.textContent = "loading Python (12 MB, once)";
      break;
    case "loaded":
      status.textContent = "";
      break;
    case "edit":
      edited = data.path;
      break;
    case "failed":
      terminal.write(`\x1b[1;31m${data.message}\x1b[0m\n`);
      showPrompt();
      break;
    default:
      ({ files, dir } = data);
      showPrompt();
      if (edited !== undefined && files.has(edited)) {
        openEditor(edited);
      }
  }
}

function start(previous?: Snapshot): void {
  worker = new Worker("worker.js", { type: "module" });
  worker.addEventListener("message", receive);
  worker.addEventListener("error", (event) => {
    terminal.write(`\x1b[1;31mthe page is broken: ${event.message}\x1b[0m\n`);
  });
  send({ type: "start", files: previous, dir });
}

terminal.onData((data) => {
  if (prompt.isActive) {
    prompt.input(data);
  } else if (data === "\x03") {
    // The worker is busy and cannot listen, so a new one takes over the files.
    worker.terminate();
    terminal.write("^C\n");
    start(files);
  }
});

editor.addEventListener("input", () => {
  if (edited !== undefined) {
    const data = new TextEncoder().encode(editor.value);
    files.set(edited, data);
    send({ type: "write", path: edited, data });
  }
});

dialog.addEventListener("close", () => {
  edited = undefined;
  terminal.focus();
});

for (const button of document.querySelectorAll<HTMLButtonElement>("#commands button")) {
  button.addEventListener("click", () => {
    if (prompt.isActive) {
      prompt.enter(button.dataset.line ?? button.textContent ?? "");
    }
    terminal.focus();
  });
}

terminal.write(WELCOME);
start();
terminal.focus();
