/** Prints every docstring, or every other comment, with the code that it describes. */

import { readFileSync } from "node:fs";
import process from "node:process";

interface Match {
  file: string;
  text: string;
  range: { start: { line: number } };
}

const RULE = `
id: comments
language: rust
rule:
  any:
    - kind: line_comment
    - kind: block_comment
`;
const DOC_MARKERS = ["///", "//!", "/**", "/*!"];
// Attributes come between a docstring and its item.
const ATTRIBUTE = /^\s*(?:#\[|\)\])/u;

const [kind, ...paths] = process.argv.slice(2);
if (kind !== "docs" && kind !== "comments") {
  console.error("usage: list.ts {docs,comments} [PATH...]");
  process.exit(2);
}
if (paths.length === 0) {
  paths.push("src", "tests", "examples");
}

const { exitCode, stdout } = Bun.spawnSync(
  ["ast-grep", "scan", "--inline-rules", RULE, "--json=compact", ...paths],
  { stderr: "inherit" },
);
if (exitCode !== 0) {
  process.exit(exitCode);
}

const comments = new Map<string, Map<number, number>>();
for (const match of JSON.parse(stdout.toString()) as Match[]) {
  const text = match.text.replace(/\n+$/u, "");
  const isDoc = DOC_MARKERS.some((marker) => text.startsWith(marker)) && !text.startsWith("////");
  if (isDoc !== (kind === "docs")) {
    continue;
  }
  const heights = comments.get(match.file) ?? new Map<number, number>();
  heights.set(match.range.start.line, text.split("\n").length);
  comments.set(match.file, heights);
}

for (const file of [...comments.keys()].sort((a, b) => a.localeCompare(b))) {
  const heights = comments.get(file) ?? new Map<number, number>();
  const lines = readFileSync(file, "utf8").replace(/\n$/u, "").split("\n");
  let end = 0;
  for (const start of [...heights.keys()].sort((a, b) => a - b)) {
    if (start < end) {
      continue;
    }
    end = start;
    for (let height = heights.get(end); height; height = heights.get(end)) {
      end += height;
    }
    while (ATTRIBUTE.test(lines[end] ?? "")) {
      end += 1;
    }
    console.log([`${file}:${start + 1}`, ...lines.slice(start, end + 1), ""].join("\n"));
  }
}
