/** Checks that tj and oj-verify agree on real libraries. */

import { closeSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import process from "node:process";
import { parseArgs } from "node:util";

interface Library {
  url: string;
  rev: string;
  include?: string[];
  verify?: string[];
}
interface Manifest {
  libraries: Record<string, Library>;
  programs: Record<string, string>;
}
type Files = { directory: string; path: string }[];

const HERE = import.meta.dir;
const ROOT = resolve(HERE, "../..");
const BUILD = join(ROOT, "target/debug");
const WORK = join(ROOT, "target/compare");
const MACOS = process.platform === "darwin";
const PROGRAMS = "programs";
const STEPS = ["detect", "verify", "all"];

// Apple's compiler has no `bits/stdc++.h`.
const HEADERS = `
algorithm array atomic bitset cassert cctype cfloat chrono climits cmath complex condition_variable
cstddef cstdint cstdio cstdlib cstring ctime deque exception fstream functional initializer_list
iomanip ios iostream istream iterator limits list locale map memory mutex new numeric optional
ostream queue random ratio regex set sstream stack stdexcept streambuf string string_view thread
tuple type_traits typeindex typeinfo unordered_map unordered_set utility valarray variant vector
`;

const SPACES = /\s+/u;

// The SDK of Nix doesn't work with the compiler of Xcode.
const { SDKROOT: _sdk, DEVELOPER_DIR: _developer, ...ENV } = process.env;

async function main(): Promise<void> {
  const manifest = Bun.TOML.parse(readFileSync(join(HERE, "libraries.toml"), "utf8")) as Manifest;
  const { libraries, programs } = manifest;
  const choices = [...Object.keys(libraries), PROGRAMS];
  const { step, names } = parseArguments(choices);

  run(["cargo", "build", "--quiet", "--bin", "tj", "--example", "compare"], ROOT);
  mkdirSync(WORK, { recursive: true });

  const differences: string[] = [];
  const files: Files = [];
  for (const name of names) {
    const directory = join(WORK, name);
    const library = libraries[name];
    writeConfig(directory, library?.include ?? []);
    if (library) {
      checkOut(directory, library);
      files.push(...(library.verify ?? []).map((path) => ({ directory, path })));
    } else {
      mkdirSync(directory, { recursive: true });
      for (const [path, source] of Object.entries(programs)) {
        writeFileSync(join(directory, path), source);
        files.push({ directory, path });
      }
    }
    if (step !== "verify") {
      differences.push(...detect(directory));
    }
  }
  if (step !== "detect") {
    differences.push(...(await verify(files)));
  }
  console.log([`${differences.length} differences`, ...differences].join("\n"));
  process.exitCode = differences.length > 0 ? 1 : 0;
}

function parseArguments(choices: string[]): { step: string; names: string[] } {
  const usage = `usage: compare.ts [${STEPS.join("|")}] [NAME...]

\`detect\` compares the problem and the tolerance of every verification file, and \`verify\` compares
the results of running some of them. Everything is kept in \`target/compare\`.

names: ${choices.join(", ")} [default: all of them]`;
  const fail = (message: string): never => {
    console.error(`${usage}\n\nerror: ${message}`);
    process.exit(2);
  };

  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: { help: { type: "boolean", short: "h" } },
  });
  if (values.help) {
    console.log(usage);
    process.exit();
  }
  const [step = "all", ...names] = positionals;
  if (!STEPS.includes(step)) {
    fail(`no such step: ${step}`);
  }
  const unknown = names.filter((name) => !choices.includes(name));
  if (unknown.length > 0) {
    fail(`no such library: ${unknown.join(", ")}`);
  }
  return { step, names: names.length > 0 ? names : choices };
}

function configOf(directory: string): string {
  return `${directory}.toml`;
}

/** Writes the config file of a library. Many libraries need x86-64, so macOS runs programs in Rosetta. */
function writeConfig(directory: string, include: string[]): void {
  let compiler = "g++";
  const flags = ["-std=c++20", "-O2", "-w", "-march=haswell"];
  flags.push(...include.map((path) => `-I${path}`));
  if (MACOS) {
    const header = join(WORK, "include/bits/stdc++.h");
    mkdirSync(dirname(header), { recursive: true });
    const names = HEADERS.trim().split(SPACES);
    writeFileSync(header, names.map((name) => `#include <${name}>\n`).join(""));
    compiler = "/usr/bin/clang++";
    flags.push("-arch", "x86_64", "-isystem", join(WORK, "include"));
    // Both tools have this in their defaults.
    flags.push("-Wl,-stack_size,0x10000000");
  }
  writeFileSync(
    configOf(directory),
    `[[languages.cpp.environments]]
CXX = ${JSON.stringify(compiler)}
CXXFLAGS = ${JSON.stringify(flags)}
`,
  );
}

/** Gets the pinned revision, and edits only what one of the tools cannot read. */
function checkOut(directory: string, { url, rev }: Library): void {
  const git = (...args: string[]) => run(["git", "-C", directory, ...args], ROOT);
  mkdirSync(directory, { recursive: true });
  git("init", "--quiet");
  const cached = Bun.spawnSync(["git", "-C", directory, "cat-file", "-e", `${rev}^{commit}`]);
  if (!cached.success) {
    console.error(`cloning ${url}`);
    git("fetch", "--quiet", "--depth", "1", url, rev);
  }
  git("checkout", "--quiet", "--force", rev);

  // oj-verify knows only its own name for the comments.
  const replacements = [["competitive-verifier:", "verification-helper:"]];
  if (MACOS) {
    replacements.push(["= __float128;", "= long double;"]);
  }
  const glob = new Bun.Glob("**/*.[ch]pp");
  for (const path of glob.scanSync({ cwd: directory, dot: true, absolute: true })) {
    // Not all files are UTF-8, and this keeps every byte.
    const old = readFileSync(path, "latin1");
    const text = replacements.reduce((edited, [from, to]) => edited.replaceAll(from, to), old);
    if (text !== old) {
      writeFileSync(path, text, "latin1");
    }
  }
}

/** Returns the differences in what the tools detect in a library. */
function detect(directory: string): string[] {
  const results = (...command: string[]): Map<string, unknown> =>
    new Map(JSON.parse(run([...command, configOf(directory)], directory, "ignore")));
  const ours = results(join(BUILD, "examples/compare"));
  const theirs = results("python3", join(HERE, "detect_oj_verify.py"));

  const name = basename(directory);
  const unreadable = [...theirs.values()].filter((result) => result === "error").length;
  console.log(`${name}: ${theirs.size} files, ${unreadable} that oj-verify cannot read`);
  return [...new Set([...ours.keys(), ...theirs.keys()])]
    .sort((a, b) => a.localeCompare(b))
    .filter((path) => !Bun.deepEquals(ours.get(path), theirs.get(path)))
    .map((path) => {
      const [our, their] = [ours, theirs].map((found) => JSON.stringify(found.get(path)));
      return `${name}/${path}: tj ${our}, oj-verify ${their}`;
    });
}

/** Returns the differences in the results of the files. */
async function verify(files: Files): Promise<string[]> {
  // The tools have caches of their own, so they can run at the same time.
  const [ours, theirs] = await Promise.all([runAll("tj", files), runAll("oj-verify", files)]);
  const count = (results: boolean[]) => results.filter(Boolean).length;
  console.log(
    `${files.length} files run: tj passed ${count(ours)}, oj-verify passed ${count(theirs)}`,
  );
  return files.flatMap(({ directory, path }, i) =>
    ours[i] === theirs[i]
      ? []
      : [
          `${basename(directory)}/${path}: ` +
            `tj ${describe(ours[i])}, oj-verify ${describe(theirs[i])}`,
        ],
  );
}

/** Runs a tool on one file at a time, as only the exit status is comparable. */
async function runAll(tool: "tj" | "oj-verify", files: Files): Promise<boolean[]> {
  const results: boolean[] = [];
  for (const { directory, path } of files) {
    const name = basename(directory);
    const config = configOf(directory);
    // One of the programs never ends.
    const tle = name === PROGRAMS ? "5" : "60";
    let command = ["oj-verify", "--config-file", config, "run", "--tle", tle, path];
    if (tool === "tj") {
      const tj = join(BUILD, "tj");
      command = [tj, "verify", "--config-file", config, "--force", "--tle", tle, path];
    } else {
      rmSync(join(directory, ".verify-helper/timestamps.local.json"), { force: true });
    }

    const log = join(WORK, "logs", tool, `${name}-${path.replaceAll("/", "_")}.log`);
    mkdirSync(dirname(log), { recursive: true });
    const output = openSync(log, "w");
    const options = { cwd: directory, env: ENV, stdout: output, stderr: output };
    // biome-ignore lint/performance/noAwaitInLoops: the files share caches
    const passed = (await Bun.spawn(command, options).exited) === 0;
    closeSync(output);
    results.push(passed);
    console.error(`${tool}: ${name}/${path} ${describe(passed)}`);
  }
  return results;
}

function describe(passed: boolean | undefined): string {
  return passed ? "passed" : "failed";
}

/** Returns the output of a command that has to succeed. */
function run(command: string[], cwd: string, stderr: "inherit" | "ignore" = "inherit"): string {
  const result = Bun.spawnSync(command, { cwd, env: ENV, stdout: "pipe", stderr });
  if (!result.success) {
    throw new Error(`${command.join(" ")} failed`);
  }
  return result.stdout.toString();
}

await main();
