/** Finds and updates the libraries that `just compare` runs on. */

import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Outdated, outdated, ROOT, read, revision, run, SHORT } from "./common.ts";

interface Library {
  url: string;
  rev: string;
  include?: string[];
  verify?: string[];
}
interface Manifest {
  libraries: Record<string, Library>;
}

const LIBRARIES = join(ROOT, "tools/compare/libraries.toml");

function libraries(): [string, Library][] {
  return Object.entries((Bun.TOML.parse(read(LIBRARIES)) as Manifest).libraries);
}

function findLibraries(): Promise<Outdated[]> {
  return outdated(libraries(), async ([name, { url, rev }]) => {
    const head = await revision(url, "HEAD");
    return { name, current: rev.slice(0, SHORT), latest: head.slice(0, SHORT) };
  });
}

/** Leaves a library alone if files that `libraries.toml` names are gone from it. */
async function updateLibraries(): Promise<void> {
  const checked = await Promise.all(
    libraries().map(async ([name, library]) => {
      const head = await revision(library.url, "HEAD");
      const missing = head === library.rev ? [] : await missingFiles(library, head);
      return { name, rev: library.rev, head, missing };
    }),
  );
  let source = read(LIBRARIES);
  for (const { rev, head } of checked.filter(({ missing }) => missing.length === 0)) {
    source = source.replace(rev, head);
  }
  writeFileSync(LIBRARIES, source);
  const moved = checked.filter(({ missing }) => missing.length > 0);
  if (moved.length > 0) {
    const list = moved.map(({ name, missing }) => `${name} no longer has ${missing.join(", ")}`);
    throw new Error(`${list.join("; ")}. Edit libraries.toml by hand`);
  }
}

async function missingFiles(library: Library, rev: string): Promise<string[]> {
  const repository = mkdtempSync(join(tmpdir(), "tj-update-"));
  const git = ["git", "-C", repository];
  try {
    await run(["git", "init", "--quiet", "--bare", repository]);
    await run([...git, "fetch", "--quiet", "--depth=1", "--filter=blob:none", library.url, rev]);
    const files = await run([...git, "ls-tree", "-r", "-t", "-z", "--name-only", rev]);
    const existing = new Set(files.split("\0"));
    return [...(library.include ?? []), ...(library.verify ?? [])].filter(
      (path) => !existing.has(path),
    );
  } finally {
    rmSync(repository, { recursive: true });
  }
}

export { findLibraries, updateLibraries };
