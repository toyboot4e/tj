import type { loadPyodide } from "pyodide";
import { HOME } from "./fixtures.ts";
import type { FromWorker, ToWorker } from "./messages.ts";
import { Python } from "./python.ts";
import { needsPython, System } from "./system.ts";

/** The part of a worker that the types of pages lack. */
const scope = self as unknown as {
  postMessage: (message: FromWorker) => void;
  onmessage: (event: MessageEvent<ToWorker>) => void;
};
const post = (message: FromWorker) => scope.postMessage(message);

let system: System | undefined;

async function loadPython(): Promise<Python> {
  const url = new URL("pyodide/", self.location.href).href;
  const module: { loadPyodide: typeof loadPyodide } = await import(`${url}pyodide.mjs`);
  return new Python(await module.loadPyodide({ indexURL: url }));
}

const python = loadPython();
// Whoever waits for it gets the error.
python.catch(() => undefined);

async function handle(message: ToWorker): Promise<void> {
  if (message.type === "start") {
    const tj = await WebAssembly.compileStreaming(fetch(new URL("tj.wasm", self.location.href)));
    system = new System(tj, (path) => post({ type: "edit", path }));
    if (message.files) {
      system.files.remove(HOME);
      system.files.createDirectory(HOME);
      system.files.restore(message.files);
      system.shell.dir = message.dir ?? HOME;
    }
    post({ type: "ready", files: system.files.snapshot(HOME), dir: system.shell.dir });
    return;
  }
  if (!system) {
    throw new Error("the worker has not started");
  }
  if (message.type === "write") {
    system.files.write(message.path, message.data);
    return;
  }
  if (!system.python && needsPython(message.line)) {
    post({ type: "waiting" });
    system.python = await python;
    post({ type: "loaded" });
  }
  const write = (data: Uint8Array) => post({ type: "output", data: data.slice() });
  try {
    system.shell.run(message.line, { stdin: new Uint8Array(), out: write, err: write });
  } catch (e) {
    write(new TextEncoder().encode(`sh: ${e}\n`));
  }
  if (!system.files.isDirectory(HOME)) {
    system.files.createDirectory(HOME);
  }
  post({ type: "done", files: system.files.snapshot(HOME), dir: system.shell.dir });
}

// Messages must not overtake those that wait.
let last = Promise.resolve();
scope.onmessage = ({ data }) => {
  last = last
    .then(() => handle(data))
    .catch((e) => post({ type: "failed", message: e instanceof Error ? e.message : String(e) }));
};
