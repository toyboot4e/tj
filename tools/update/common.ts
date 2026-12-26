/** What the updaters share. */

import { readFileSync } from "node:fs";
import { resolve } from "node:path";

export interface Outdated {
  name: string;
  current: string;
  latest: string;
}

export const ROOT = resolve(import.meta.dir, "../..");
export const SHORT = 10;

export async function outdated<T>(
  items: T[],
  check: (item: T) => Promise<Outdated>,
): Promise<Outdated[]> {
  const checked = await Promise.all(items.map(check));
  return checked.filter(({ current, latest }) => current !== latest);
}

export async function revision(url: string, ref: string): Promise<string> {
  const [rev] = (await run(["git", "ls-remote", url, ref])).split("\t");
  if (!rev) {
    throw new Error(`${url} has no ${ref}`);
  }
  return rev;
}

export function read(path: string): string {
  return readFileSync(path, "utf8");
}

/** Returns the output, with that to stderr after it, as Cargo reports updates there. */
export async function run(command: string[]): Promise<string> {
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
