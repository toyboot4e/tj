/** Finds and updates outdated crates. */

import { join } from "node:path";
import { type Outdated, ROOT, read, run } from "./common.ts";

type Dependencies = Record<string, string | { version?: string }>;
interface CargoTables {
  dependencies?: Dependencies;
  "dev-dependencies"?: Dependencies;
  "build-dependencies"?: Dependencies;
}
interface CargoToml extends CargoTables {
  target?: Record<string, CargoTables>;
}
type Kind = "compatible" | "breaking" | "held";

const CRATE =
  /^ *(?<status>Updating|Unchanged) (?<name>\S+) v(?<current>\S+)(?: -> v(?<compatible>\S+))?(?: \(available: v(?<latest>[^\s,)]+).*\))?$/gmu;
const PLAIN_VERSION = /^\d/u;

async function crates(wanted: Kind): Promise<Outdated[]> {
  const raisable = new Set(
    requirements()
      .filter(([, version]) => PLAIN_VERSION.test(version))
      .map(([name]) => name),
  );
  const output = await run(["cargo", "update", "--dry-run", "--verbose", "--color", "never"]);
  return [...output.matchAll(CRATE)].flatMap(({ groups = {} }) => {
    const { name = "", current = "", compatible, latest } = groups;
    if (wanted === "compatible") {
      return compatible ? [{ name, current, latest: compatible }] : [];
    }
    const kind = raisable.has(name) ? "breaking" : "held";
    return latest && kind === wanted ? [{ name, current: compatible ?? current, latest }] : [];
  });
}

function requirements(): [string, string][] {
  const manifest = Bun.TOML.parse(read(join(ROOT, "Cargo.toml"))) as CargoToml;
  return [manifest, ...Object.values(manifest.target ?? {})]
    .flatMap((table) => [
      table.dependencies,
      table["dev-dependencies"],
      table["build-dependencies"],
    ])
    .flatMap((dependencies) => Object.entries(dependencies ?? {}))
    .map(([name, value]) => [name, (typeof value === "string" ? value : value.version) ?? ""]);
}

/** Leaves requirements such as `~1.0` alone, as they hold a crate back on purpose. */
async function updateRequirements(): Promise<void> {
  const held = requirements().filter(([, version]) => !PLAIN_VERSION.test(version));
  const exclude = held.flatMap(([name]) => ["--exclude", name]);
  await run(["cargo", "upgrade", "--incompatible", "allow", "--compatible", "ignore", ...exclude]);
}

export { crates, updateRequirements };
