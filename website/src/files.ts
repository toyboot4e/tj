import { Directory, File, type Inode } from "@bjorn3/browser_wasi_shim";

/** The content of files by their absolute paths. Those of directories end with `/`. */
export type Snapshot = Map<string, Uint8Array>;

export class FileError extends Error {}

/** Sorts texts in the same way everywhere, unlike by locale. */
export function byText(a: string, b: string): number {
  if (a === b) {
    return 0;
  }
  return a < b ? -1 : 1;
}

/** Resolves a path against a directory, without `.` and `..`. */
export function resolve(dir: string, path: string): string {
  const parts: string[] = [];
  for (const part of (path.startsWith("/") ? path : `${dir}/${path}`).split("/")) {
    if (part === "..") {
      parts.pop();
    } else if (part !== "" && part !== ".") {
      parts.push(part);
    }
  }
  return `/${parts.join("/")}`;
}

export function parent(path: string): string {
  return resolve(path, "..");
}

export function baseName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}

/** Files in memory, which WASI programs can use too. All paths are absolute. */
export class FileTree {
  readonly root = new Directory([]);

  find(path: string): Inode | undefined {
    let inode: Inode | undefined = this.root;
    for (const part of path.split("/").filter(Boolean)) {
      inode = inode instanceof Directory ? inode.contents.get(part) : undefined;
    }
    return inode;
  }

  isDirectory(path: string): boolean {
    return this.find(path) instanceof Directory;
  }

  isFile(path: string): boolean {
    return this.find(path) instanceof File;
  }

  read(path: string): Uint8Array {
    const inode = this.find(path);
    if (inode instanceof File) {
      return inode.data;
    }
    throw new FileError(inode ? `${path}: is a directory` : `${path}: no such file`);
  }

  /** Writes a file, and creates its directory if needed. */
  write(path: string, data: Uint8Array): void {
    if (this.isDirectory(path)) {
      throw new FileError(`${path}: is a directory`);
    }
    this.createDirectory(parent(path)).contents.set(baseName(path), new File(data));
  }

  createDirectory(path: string): Directory {
    let dir = this.root;
    for (const part of path.split("/").filter(Boolean)) {
      let next = dir.contents.get(part);
      if (!next) {
        next = new Directory([]);
        dir.contents.set(part, next);
      }
      if (!(next instanceof Directory)) {
        throw new FileError(`${path}: not a directory`);
      }
      dir = next;
    }
    return dir;
  }

  /** Lists the names in a directory in order. Those of directories end with `/`. */
  list(path: string): string[] {
    const inode = this.find(path);
    if (!(inode instanceof Directory)) {
      throw new FileError(`${path}: ${inode ? "not a directory" : "no such directory"}`);
    }
    return [...inode.contents]
      .map(([name, entry]) => (entry instanceof Directory ? `${name}/` : name))
      .sort(byText);
  }

  remove(path: string): void {
    const dir = this.find(parent(path));
    if (!(dir instanceof Directory && dir.contents.delete(baseName(path)))) {
      throw new FileError(`${path}: no such file or directory`);
    }
  }

  /** Copies what is under a directory. */
  snapshot(path: string): Snapshot {
    const files: Snapshot = new Map();
    const prefix = path === "/" ? "" : path;
    for (const name of this.list(path)) {
      const child = `${prefix}/${name}`;
      if (name.endsWith("/")) {
        files.set(child, new Uint8Array());
        for (const [key, data] of this.snapshot(child.slice(0, -1))) {
          files.set(key, data);
        }
      } else {
        files.set(child, this.read(child).slice());
      }
    }
    return files;
  }

  restore(files: Snapshot): void {
    for (const [path, data] of files) {
      if (path.endsWith("/")) {
        this.createDirectory(path);
      } else {
        this.write(path, data);
      }
    }
  }
}
