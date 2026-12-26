/** Builds the page to `dist`, next to the `tj.wasm` that `just wasm` puts there. */

import { cp, mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import process from "node:process";

const ROOT = import.meta.dir;
const DIST = resolve(ROOT, "dist");
const PYODIDE = [
  "pyodide.mjs",
  "pyodide.asm.mjs",
  "pyodide.asm.wasm",
  "python_stdlib.zip",
  "pyodide-lock.json",
];

await mkdir(resolve(DIST, "pyodide"), { recursive: true });
await Bun.build({
  entrypoints: [resolve(ROOT, "src/main.ts"), resolve(ROOT, "src/worker.ts")],
  outdir: DIST,
  target: "browser",
  minify: true,
});
let html = await Bun.file(resolve(ROOT, "index.html")).text();
const { SITE_URL } = process.env;
if (SITE_URL) {
  // Sites that show previews of links need a full URL.
  const image = new URL("og.png", SITE_URL.replace(/\/*$/, "/"));
  html = html.replace('content="og.png"', `content="${image}"`);
}
const copy = (from: string, to: string) => cp(resolve(ROOT, from), resolve(DIST, to));
await Promise.all([
  copy("icon.svg", "icon.svg"),
  copy("manifest.webmanifest", "manifest.webmanifest"),
  Bun.write(resolve(DIST, "index.html"), html),
  copy("style.css", "style.css"),
  copy("node_modules/@xterm/xterm/css/xterm.css", "main.css"),
  ...PYODIDE.map((name) => copy(`node_modules/pyodide/${name}`, `pyodide/${name}`)),
]);
