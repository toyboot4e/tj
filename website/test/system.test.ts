import { beforeAll, expect, test as it } from "bun:test";
import { loadPyodide } from "pyodide";
import { Sink } from "../src/program.ts";
import { Python } from "../src/python.ts";
import { needsPython, System } from "../src/system.ts";

const WASM = new URL("../dist/tj.wasm", import.meta.url);

let tj: WebAssembly.Module;
let python: Python;

beforeAll(async () => {
  tj = await WebAssembly.compile(await Bun.file(WASM).arrayBuffer());
  python = new Python(await loadPyodide());
}, 60_000);

/** Runs lines one after another in a new system, and returns the last output without colors. */
function run(...lines: string[]): { status: number; text: string; system: System } {
  const system = new System(tj, () => undefined);
  system.python = python;
  let status = 0;
  let text = "";
  for (const line of lines) {
    const sink = new Sink();
    status = system.shell.run(line, { stdin: new Uint8Array(), out: sink.write, err: sink.write });
    text = Bun.stripANSI(new TextDecoder().decode(sink.bytes()));
  }
  return { status, text, system };
}

const DOWNLOAD =
  "cd ~/contest-demo/a && rm -rf tests && tj download -d tests https://atcoder.jp/contests/contest-demo/tasks/contest-demo_a";

const page = await Bun.file(new URL("../index.html", import.meta.url)).text();
const BUTTONS = [...page.matchAll(/data-line="([^"]+)"/g)].map(([, line = ""]) => line);

it.each(BUTTONS)("runs the button alone and again: %s", (line) => {
  const isWrong = / test .*(wrong|slow)|verify/.test(line);
  const quick = line.replace("--tle 1", "--tle 0.2");
  for (const lines of [[quick], [quick, quick]]) {
    const { status, text } = run(...lines);
    expect(text).not.toMatch(/^error: (?!verify\/table_wrong)/m);
    expect(status).toBe(Number(isWrong));
  }
});

it("shows help", () => {
  const { status, text } = run("tj --help");
  expect(status).toBe(0);
  expect(text).toContain("Usage: tj");
});

it("downloads and tests", () => {
  expect(run(DOWNLOAD).text).toContain("saved 3 cases");
  const accepted = run(DOWNLOAD, "tj test -c 'python3 main.py'");
  expect(accepted.text).toContain("AC × 3");
  expect(accepted.status).toBe(0);
  const wrong = run(DOWNLOAD, "tj test -c 'python3 wrong.py'");
  expect(wrong.text).toContain("AC × 2, WA × 1");
  expect(wrong.text).toContain("-294967296");
  expect(wrong.status).toBe(1);
});

it("stops slow programs", () => {
  const { text } = run(DOWNLOAD, "tj test -c 'python3 slow.py' --tle 0.2 sample-1");
  expect(text).toContain("TLE × 1");
  expect(text).not.toContain("KeyboardInterrupt");
  // The next program must not see the interrupt.
  expect(run(DOWNLOAD, "tj test -c 'python3 main.py'").text).toContain("AC × 3");
});

it("reports runtime errors", () => {
  const { text } = run(DOWNLOAD, "echo 'print(1 // 0)' > x.py", "tj test -c 'python3 x.py'");
  expect(text).toContain("RE × 3");
  expect(text).toContain("ZeroDivisionError");
  expect(text).toContain("exit status: 1");
  expect(text).not.toContain("runner");
});

it("reports missing programs", () => {
  const { status, text } = run(DOWNLOAD, "tj test");
  expect(status).toBe(1);
  expect(text).toContain("./a.out");
});

it("runs scripts", () => {
  const code = "echo '#!/usr/bin/env python3' > a.out && echo 'print(int(input()) * 2)' >> a.out";
  expect(run(DOWNLOAD, code, "tj test").text).toContain("AC × 3");
});

it("creates contests", () => {
  const { text } = run("tj new contest-demo-2", "cd contest-demo-2/b && tj task && ls . tests");
  expect(text).toContain("Reversed Words");
  expect(text).toContain("main.py");
  expect(run("tj new contest-demo-2", "ls contest-demo-2/b/tests").text).toContain("sample-1.in");
});

it("verifies", () => {
  const { status, text, system } = run("cd library", "tj verify");
  expect(text).toContain("2 verified, 1 failed");
  expect(text).toContain("── diff  - expected  + output");
  expect(status).toBe(1);
  const verify = (change: string) => {
    const sink = new Sink();
    const line = `${change}; tj verify`;
    system.shell.run(line, { stdin: new Uint8Array(), out: sink.write, err: sink.write });
    return Bun.stripANSI(new TextDecoder().decode(sink.bytes()));
  };
  expect(verify("true")).toContain("2 verified (2 passed before), 1 failed, 0 ignored, 0 not run");
  expect(verify("rm verify/*wrong*")).toContain("2 verified, 0 failed");
  expect(verify("echo 'x = 1' >> fenwick_tree.py")).toContain("2 verified, 0 failed");
  expect(verify("echo 'x = ' >> fenwick_tree.py")).toContain("1 failed");
});

it("shows diffs", () => {
  const { text } = run("cd table", "tj test -c 'python3 wrong.py'");
  expect(text).toContain("── diff  - expected  + output");
  expect(text).toContain("49 54 63");
});

it("finds counterexamples", () => {
  const command =
    "tj generate-input 'python3 gen.py {seed}' -c 'python3 main.py' --hack 'python3 wrong.py'";
  expect(run("cd contest-demo/a", command).text).toContain("saved tests/hack-000.in");
});

it("shows standings and history", () => {
  expect(run("tj standings -c contest-demo").text).toContain("carol");
  expect(run("tj history").text).toContain("abc301");
});

it("runs Python programs", () => {
  expect(run("echo 5 | python3 contest-demo/a/main.py").text).toBe("10\n");
  expect(run("python3 -c 'print(open(0).read())' < contest-demo/a/task.md").text).toContain(
    "Print twice",
  );
  expect(run("echo 6 | python3 contest-demo/a/main.py").text).toBe("12\n");
  expect(run("python3 -c 'import sys; sys.exit(3)'").status).toBe(3);
  expect(run('python3 -c \'open("new", "w").write("x")\'', "cat new").text).toBe("x");
  expect(run("python3 none.py").status).toBe(2);
});

it("handles shell syntax", () => {
  expect(run("echo 'a  b' \"$HOME\" $? ~/x \\*").text).toBe("a  b /home/me 0 /home/me/x *\n");
  expect(run("ls contest-demo/a/*.py | head -n 1").text).toBe("contest-demo/a/gen.py\n");
  expect(run("false && echo a || echo b; echo c").text).toBe("b\nc\n");
  expect(run("echo a > x; echo b >> x; cp x y; mv y z; rm x; cat z").text).toBe("a\nb\n");
  expect(run("cp -r contest-demo/a copy && ls copy").text).toContain("main.py");
  expect(run("echo a > ~/x; cat < $HOME/x").text).toBe("a\n");
  expect(run("nothing").status).toBe(127);
  expect(run("echo 'a").status).toBe(2);
  expect(run("cd nowhere").status).toBe(1);
});

it("shows recordings of interactive commands", () => {
  expect(run("cat recordings/test-interactive.ansi").text).toContain("j/k case");
  expect(run("cat recordings/standings.ansi").text).toContain("f favorites");
  const submit = run("cat recordings/submit.ansi").text;
  expect(submit).toContain("$ tj submit");
  expect(submit).toContain("$ tj watch");
  expect(submit).toMatch(/\nWJ .*\n2\/3 .*\nAC /);
  expect(run("cat recordings/login.ansi").text).toContain("REVEL_SESSION: ******");
  expect(run("cat recordings/test-reactive.ansi").text).toContain("judge: exit status: 0");
});

it("knows what needs Python", () => {
  for (const line of [
    "",
    "ls",
    "tj",
    "tj --help",
    "tj d url",
    "cat contest-demo/a/main.py",
    "tj new x",
  ]) {
    expect(needsPython(line)).toBe(false);
  }
  for (const line of [
    "tj t",
    "tj verify",
    "python3 x",
    "./a.out",
    "ls | python3 x",
    "cd a && tj t",
  ]) {
    expect(needsPython(line)).toBe(true);
  }
});

it("starts with what `tj new` creates", () => {
  const read = "cat contest.acc.json; ls . a b c b/tests; cat b/main.py b/tests/*";
  const initial = run(
    "cd contest-demo",
    "rm a/gen.py a/slow.py a/wrong.py a/task.md b/task.md c/task.md",
    read,
  ).text;
  const created = run("rm -rf contest-demo; tj new contest-demo", "cd contest-demo", read).text;
  expect(created).toBe(initial);
});
