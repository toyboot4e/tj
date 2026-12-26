/** Measures the size, speed and build time of tj, and compares them with earlier commits. */

import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { machine, tmpdir, type } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";

const CASES = 50;
const ROUNDS = 15;
const CHARTED_COMMITS = 30;
const LINE_END = /\r?\n/u;
const REPEATED = / \(\*\)$/u;
const SUFFIX = process.platform === "win32" ? ".exe" : "";
const TITLES = {
  size: "Executable size (MB)",
  crates: "Dependencies (crates)",
  build: "Clean release build (s)",
  startup: "`tj --version` (relative)",
  test: `\`tj test\` with ${CASES} cases (relative)`,
};
type Key = keyof typeof TITLES;
const KEYS = Object.keys(TITLES) as Key[];

/** How much a metric may grow in one step. Timings on shared runners are too noisy to fail on. */
const FAIL_ABOVE: Partial<Record<Key, number>> = { size: 0.05 };
const WARN_ABOVE: Partial<Record<Key, number>> = { build: 0.25, startup: 0.25, test: 0.25 };

type Metrics = Record<Key, number> & { image: string; rustc: string };
type Platforms = Record<string, Metrics>;
interface Commit {
  commit: string;
  date: string;
  /** Records from before a metric was added lack it. */
  platforms: Record<string, Partial<Metrics>>;
}

const USAGE = `usage: metrics.ts measure
       metrics.ts report HISTORY_DIRECTORY COMMIT MEASURED...`;

function main(): void {
  const [command, ...args] = process.argv.slice(2);
  const [history, commit, ...measured] = args;
  if (command === "measure" && args.length === 0) {
    console.log(JSON.stringify(measure(), null, 2));
  } else if (command === "report" && history && commit && measured.length > 0) {
    report(history, commit, measured);
  } else {
    console.error(USAGE);
    process.exit(2);
  }
}

/** Builds tj and returns its metrics. */
function measure(): Metrics & { platform: string } {
  // This also downloads the crates, so that the time of the release build leaves it out.
  output("cargo", "build", "--locked", "--example", "stub");
  const directory = mkdtempSync(join(tmpdir(), "tj-build-"));
  try {
    return measureRelease(directory);
  } finally {
    rmSync(directory, { recursive: true });
  }
}

/** Builds tj in an empty directory, without any cache, and returns the metrics of that build. */
function measureRelease(directory: string): Metrics & { platform: string } {
  const command = ["cargo", "build", "--locked", "--release", "--target-dir", directory];
  const build = round(milliseconds(command) / 1000);
  const tj = join(directory, "release", `tj${SUFFIX}`);
  const target = resolve(process.env.CARGO_TARGET_DIR ?? "target");
  const stub = join(target, "debug", "examples", `stub${SUFFIX}`);

  const tree = output("cargo", "tree", "--locked", "--edges=normal", "--prefix=none");
  const crates = new Set(tree.split(LINE_END).map((line) => line.replace(REPEATED, "")));
  return {
    platform: `${type()} ${machine()}`,
    image: process.env.ImageVersion ?? "local",
    rustc: output("rustc", "--version"),
    size: round(statSync(tj).size / 1e6),
    crates: crates.size - 1,
    build,
    ...measureSpeed(tj, stub),
  };
}

/** Times tj relative to bare runs of the stub, so that runners of different speed compare. */
function measureSpeed(tj: string, stub: string): { startup: number; test: number } {
  const directory = mkdtempSync(join(tmpdir(), "tj-metrics-"));
  try {
    for (let i = 0; i < CASES; i++) {
      for (const extension of ["in", "out"]) {
        writeFileSync(join(directory, `${i}.${extension}`), `${i}\n`);
      }
    }
    const solution = `'${stub.replaceAll("\\", "/")}' cat`;
    const test = [tj, "test", "--silent", "--directory", directory, "--command", solution];

    const startup: number[] = [];
    const tests: number[] = [];
    for (let i = 0; i < ROUNDS; i++) {
      // They alternate, so that a slow moment of the machine affects both sides.
      let bare = 0;
      for (let j = 0; j < CASES; j++) {
        bare += milliseconds([stub, "cat"]) / CASES;
      }
      startup.push(milliseconds([tj, "--version"]) / bare);
      tests.push(milliseconds(test) / CASES / bare);
    }
    return { startup: round(median(startup)), test: round(median(tests)) };
  } finally {
    rmSync(directory, { recursive: true });
  }
}

/** Returns how long a command takes. */
function milliseconds(command: string[]): number {
  const start = performance.now();
  run(command, "pipe");
  return performance.now() - start;
}

/** Returns the output of a command. */
function output(...command: string[]): string {
  return run(command, "inherit").trim();
}

function run(command: string[], stderr: "inherit" | "pipe"): string {
  const result = Bun.spawnSync(command, { stdin: Buffer.from("1\n"), stdout: "pipe", stderr });
  if (!result.success) {
    throw new Error(`${command.join(" ")} failed: ${result.stdout}${result.stderr ?? ""}`);
  }
  return result.stdout.toString();
}

function median(values: number[]): number {
  return values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)] ?? Number.NaN;
}

function round(value: number): number {
  return Number(value.toFixed(3));
}

/** Prints a comparison with the last commit, and updates the history and its charts. */
function report(directory: string, commit: string, measured: string[]): void {
  const path = join(directory, "history.jsonl");
  const lines = existsSync(path) ? readFileSync(path, "utf8").trim().split("\n") : [];
  // A commit that runs again replaces its record.
  const history = lines
    .map((line) => JSON.parse(line) as Commit)
    .filter((record) => record.commit !== commit);
  const previous = history.at(-1)?.platforms ?? {};
  const platforms: Platforms = {};
  for (const file of measured) {
    const { platform, ...metrics } = JSON.parse(readFileSync(file, "utf8"));
    platforms[platform] = metrics;
  }

  history.push({ commit, date: new Date().toISOString(), platforms });
  writeFileSync(path, history.map((record) => `${JSON.stringify(record)}\n`).join(""));
  writeFileSync(join(directory, "README.md"), charts(history, Object.keys(platforms)));

  if (!compare(previous, platforms)) {
    process.exitCode = 1;
  }
}

/** Prints a table of changes, and returns whether they are within the limits. */
function compare(previous: Commit["platforms"], current: Platforms): boolean {
  const errors: string[] = [];
  const row = (...cells: string[]) => console.log(`| ${cells.join(" | ")} |`);
  row("Platform", ...Object.values(TITLES));
  row("---", ...KEYS.map(() => "---:"));
  for (const [name, metrics] of Object.entries(current)) {
    const cells = KEYS.map((key) => {
      const old = previous[name]?.[key];
      if (old === undefined) {
        return `${metrics[key]}`;
      }
      const change = metrics[key] / old - 1;
      const percentage = `${change < 0 ? "" : "+"}${(change * 100).toFixed(1)}%`;
      const message = `${name}: ${TITLES[key]} changed from ${old} to ${metrics[key]} (${percentage})`;
      if (change > (FAIL_ABOVE[key] ?? Number.POSITIVE_INFINITY)) {
        errors.push(`::error::${message}`);
      } else if (change > (WARN_ABOVE[key] ?? Number.POSITIVE_INFINITY)) {
        console.error(`::warning::${message}`);
      }
      return `${metrics[key]} (${percentage})`;
    });
    row(name, ...cells);
  }
  for (const error of errors) {
    console.error(error);
  }
  return errors.length === 0;
}

/** Returns a page of charts that GitHub renders. */
function charts(history: Commit[], names: string[]): string {
  const parts = ["# Metrics\n\nCI writes this branch. All the records are in `history.jsonl`.\n"];
  for (const key of KEYS) {
    parts.push(`\n## ${TITLES[key]}\n`);
    for (const name of names) {
      const points = history
        .flatMap(({ commit, platforms }) => {
          const value = platforms[name]?.[key];
          return value === undefined ? [] : [{ label: `"${commit.slice(0, 7)}"`, value }];
        })
        .slice(-CHARTED_COMMITS);
      const labels = points.map((point) => point.label).join(", ");
      const values = points.map((point) => point.value).join(", ");
      parts.push(
        `\n\`\`\`mermaid\nxychart-beta\n    title "${name}"\n` +
          `    x-axis [${labels}]\n    line [${values}]\n\`\`\`\n`,
      );
    }
  }
  return parts.join("");
}

main();
