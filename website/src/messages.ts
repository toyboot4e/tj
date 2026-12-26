import type { Snapshot } from "./files.ts";

export type ToWorker =
  /** Comes first. The files are those of the home directory, unless they are the initial ones. */
  | { type: "start"; files?: Snapshot; dir?: string }
  | { type: "run"; line: string }
  | { type: "write"; path: string; data: Uint8Array };

export type FromWorker =
  | { type: "ready"; files: Snapshot; dir: string }
  /** The line waits for Python. */
  | { type: "waiting" }
  | { type: "loaded" }
  | { type: "output"; data: Uint8Array }
  | { type: "edit"; path: string }
  | { type: "done"; files: Snapshot; dir: string }
  | { type: "failed"; message: string };
