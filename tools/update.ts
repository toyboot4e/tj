/** Reports what is outdated in this repository, and updates it. */

import { globSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import process from "node:process";

interface Outdated {
  name: string;
  current: string;
  latest: string;
}
interface Source {
  title: string;
  /** What `just update` leaves alone, and why. */
  note?: string;
  find: () => Promise<Outdated[]>;
  update?: () => Promise<void>;
}
interface FlakeLock {
  nodes: { nixpkgs: { locked: { rev: string }; original: { ref: string } } };
}
interface Manifest {
  libraries: Record<string, { url: string; rev: string }>;
}

const ROOT = resolve(import.meta.dir, "..");
const MBX = join(ROOT, "mbx.nix");
const MBX_URL = "https://github.com/jdx/mr-boxington";
const MBX_VERSION = /version = "(?<version>[^"]+)"/u;
const MBX_BINARY = /(?<start>target = "(?<target>[^"]+)";\s*hash = ")[^"]+/gu;
const WORKFLOWS = "*.{yml,yaml}";
const ACTION = /(?<=uses: *)(?<name>(?<repo>[\w.-]+\/[\w.-]+)[\w./-]*)@(?<version>v[\d.]+)/gu;
const RELEASE = /refs\/tags\/(?<version>v?\d+\.\d+\.\d+)$/gmu;
const CRATE =
  /^ *(?<status>Updating|Unchanged) (?<name>\S+) v(?<current>\S+)(?: -> v(?<compatible>\S+))?(?: \(available: v(?<latest>[^\s,)]+).*\))?$/gmu;
const FLAKES = [".", "tools"];
const SHORT = 10;

const SOURCES: Source[] = [
  {
    title: "Crates",
    find: async () => (await crates()).filter(({ held }) => !held),
    update: async () => {
      await run(["cargo", "update"]);
    },
  },
  {
    title: "Crates held back by version requirements",
    note: "edit Cargo.toml by hand, or update the crates that need them",
    find: async () => (await crates()).filter(({ held }) => held),
  },
  {
    title: "Nixpkgs, with Rust and the linters",
    find: findNixpkgs,
    update: async () => {
      for (const flake of FLAKES) {
        // biome-ignore lint/performance/noAwaitInLoops: the flake in `tools` reads the other one.
        await run(["nix", "flake", "update", "--flake", `./${flake}`]);
      }
    },
  },
  { title: "mbx", find: findMbx, update: updateMbx },
  { title: "GitHub Actions", find: findActions, update: updateActions },
  {
    title: "Libraries of `just compare`",
    note: "edit tools/compare/libraries.toml by hand, as the files to run can move",
    find: findLibraries,
  },
];

async function main(): Promise<void> {
  const [mode, ...rest] = process.argv.slice(2);
  if ((mode !== "report" && mode !== "update") || rest.length > 0) {
    throw new Error("usage: update.ts report|update");
  }
  if (mode === "update") {
    for (const { title, update } of SOURCES) {
      if (update) {
        console.log(`Updating: ${title}`);
        // biome-ignore lint/performance/noAwaitInLoops: Nix and Cargo print their progress.
        await attempt(title, update);
      }
    }
    console.log();
  }
  const reports = await Promise.all(
    SOURCES.map(async (source) => ({ source, found: await attempt(source.title, source.find) })),
  );
  for (const { source, found } of reports) {
    if (found) {
      show(source, found);
    }
  }
}

/** Keeps a source that fails, such as one that is offline, from hiding the others. */
async function attempt<T>(title: string, action: () => Promise<T>): Promise<T | undefined> {
  try {
    return await action();
  } catch (error) {
    console.error(`error: ${title}: ${error instanceof Error ? error.message : error}`);
    process.exitCode = 1;
  }
}

function show({ title, note }: Source, found: Outdated[]): void {
  if (found.length === 0) {
    console.log(`${title}: up to date`);
    return;
  }
  console.log(`${title}: ${found.length} outdated${note ? ` (${note})` : ""}`);
  const width = Math.max(...found.map(({ name }) => name.length));
  for (const { name, current, latest } of found) {
    console.log(`  ${name.padEnd(width)}  ${current} -> ${latest}`);
  }
}

async function crates(): Promise<(Outdated & { held: boolean })[]> {
  const output = await run(["cargo", "update", "--dry-run", "--verbose", "--color", "never"]);
  return [...output.matchAll(CRATE)].flatMap(({ groups = {} }) => {
    const { name = "", current = "", compatible, latest } = groups;
    return [
      ...(compatible ? [{ name, current, latest: compatible, held: false }] : []),
      ...(latest ? [{ name, current: compatible ?? current, latest, held: true }] : []),
    ];
  });
}

function findNixpkgs(): Promise<Outdated[]> {
  return outdated(FLAKES, async (flake) => {
    const path = join(flake, "flake.lock");
    const { nodes } = JSON.parse(read(join(ROOT, path))) as FlakeLock;
    const { locked, original } = nodes.nixpkgs;
    const head = await revision("https://github.com/NixOS/nixpkgs", `refs/heads/${original.ref}`);
    return { name: path, current: locked.rev.slice(0, SHORT), latest: head.slice(0, SHORT) };
  });
}

function findLibraries(): Promise<Outdated[]> {
  const manifest = Bun.TOML.parse(read(join(ROOT, "tools/compare/libraries.toml"))) as Manifest;
  return outdated(Object.entries(manifest.libraries), async ([name, { url, rev }]) => {
    const head = await revision(url, "HEAD");
    return { name, current: rev.slice(0, SHORT), latest: head.slice(0, SHORT) };
  });
}

function findMbx(): Promise<Outdated[]> {
  const current = read(MBX).match(MBX_VERSION)?.groups?.version;
  if (!current) {
    throw new Error("no version in mbx.nix");
  }
  return outdated([current], async () => ({
    name: "mbx",
    current,
    latest: (await latestRelease(MBX_URL)).replace("v", ""),
  }));
}

async function updateMbx(): Promise<void> {
  const [found] = await findMbx();
  if (!found) {
    return;
  }
  const source = read(MBX);
  const targets = [...source.matchAll(MBX_BINARY)].map(({ groups }) => groups?.target ?? "");
  const hashes = new Map(
    await Promise.all(
      targets.map(async (target): Promise<[string, string]> => {
        const url = `${MBX_URL}/releases/download/v${found.latest}/mbx-${target}.tar.gz`;
        const output = await run(["nix", "store", "prefetch-file", "--json", url]);
        return [target, (JSON.parse(output) as { hash: string }).hash];
      }),
    ),
  );
  const updated = source
    .replace(MBX_VERSION, `version = "${found.latest}"`)
    .replace(MBX_BINARY, (_, start: string, target: string) => `${start}${hashes.get(target)}`);
  writeFileSync(MBX, updated);
}

function workflows(): string[] {
  return globSync(join(ROOT, ".github/workflows", WORKFLOWS));
}

function findActions(): Promise<Outdated[]> {
  const used = workflows().flatMap((path) => [...read(path).matchAll(ACTION)]);
  const actions = new Map(
    used.map(({ groups = {} }) => [`${groups.name}@${groups.version}`, groups]),
  );
  return outdated([...actions.values()], async ({ name = "", repo, version = "" }) => ({
    name,
    current: version,
    latest: await latestRelease(`https://github.com/${repo}`),
  }));
}

async function updateActions(): Promise<void> {
  const found = await findActions();
  if (found.length === 0) {
    return;
  }
  const latest = new Map(
    found.map(({ name, current, latest: newer }) => [`${name}@${current}`, `${name}@${newer}`]),
  );
  for (const path of workflows()) {
    writeFileSync(
      path,
      read(path).replace(ACTION, (action) => latest.get(action) ?? action),
    );
  }
  await run(["gh-actions-lock", "--no-interactive"]);
}

async function outdated<T>(items: T[], check: (item: T) => Promise<Outdated>): Promise<Outdated[]> {
  const checked = await Promise.all(items.map(check));
  return checked.filter(({ current, latest }) => current !== latest);
}

async function revision(url: string, ref: string): Promise<string> {
  const [rev] = (await run(["git", "ls-remote", url, ref])).split("\t");
  if (!rev) {
    throw new Error(`${url} has no ${ref}`);
  }
  return rev;
}

/** Returns the highest version among the tags, without prereleases. */
async function latestRelease(url: string): Promise<string> {
  const tags = await run(["git", "ls-remote", "--tags", "--refs", url]);
  const versions = [...tags.matchAll(RELEASE)].map(({ groups }) => groups?.version ?? "");
  const latest = versions.sort(Bun.semver.order).at(-1);
  if (!latest) {
    throw new Error(`${url} has no releases`);
  }
  return latest;
}

function read(path: string): string {
  return readFileSync(path, "utf8");
}

/** Returns the output, with that to stderr after it, as Cargo reports updates there. */
async function run(command: string[]): Promise<string> {
  const child = Bun.spawn(command, { cwd: ROOT, stdin: "ignore", stdout: "pipe", stderr: "pipe" });
  const [stdout, stderr, status] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  if (status !== 0) {
    // Cargo reports every retry before the cause.
    throw new Error(`${command.join(" ")} failed: ${stderr.trim().split("\n").at(-1)?.trim()}`);
  }
  return stdout + stderr;
}

await main();
