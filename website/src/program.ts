/** Where a program runs, and where its output goes. */
export interface Context {
  dir: string;
  env: Record<string, string>;
  stdin: Uint8Array;
  /** The time limit in seconds. Only Python follows it. */
  limit?: number;
  out: (data: Uint8Array) => void;
  err: (data: Uint8Array) => void;
}

export interface Result {
  status: number;
  timedOut?: boolean;
  /** In seconds. */
  elapsed?: number;
  /** In bytes. */
  memory?: number;
}

export type Execute = (argv: string[], context: Context) => Result;

export class NotFound extends Error {}

export function concat(chunks: Uint8Array[]): Uint8Array {
  const all = new Uint8Array(chunks.reduce((sum, chunk) => sum + chunk.length, 0));
  let offset = 0;
  for (const chunk of chunks) {
    all.set(chunk, offset);
    offset += chunk.length;
  }
  return all;
}

/** Collects output. */
export class Sink {
  private readonly chunks: Uint8Array[] = [];

  readonly write = (data: Uint8Array): void => {
    this.chunks.push(data.slice());
  };

  bytes(): Uint8Array {
    return concat(this.chunks);
  }
}
