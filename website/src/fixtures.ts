import { FileTree } from "./files.ts";
import { RECORDINGS } from "./recordings.ts";

export const HOME = "/home/me";

const AOJ = "https://judgedat.u-aizu.ac.jp/testcases";
const DAY = 24 * 60 * 60;

type Case = [input: string, output: string];

interface Task {
  label: string;
  title: string;
  samples: Case[];
}

interface Contest {
  id: string;
  title: string;
  tasks: Task[];
}

/** Made-up problems, whose statements are in `task.md` of each task. */
const DEMO: Contest = {
  id: "contest-demo",
  title: "Demo Contest",
  tasks: [
    {
      label: "A",
      title: "Double",
      samples: [
        ["3", "6"],
        ["0", "0"],
        ["2000000000", "4000000000"],
      ],
    },
    {
      label: "B",
      title: "Longest Run",
      samples: [
        ["aabbbc", "3"],
        ["abc", "1"],
        ["zzzzzzzz", "8"],
      ],
    },
    {
      label: "C",
      title: "Maze",
      samples: [
        ["3 4\n..#.\n#...\n###.", "5"],
        ["2 2\n.#\n#.", "-1"],
        ["1 1\n.", "0"],
      ],
    },
  ],
};

/** What `tj new` creates, as the directory of the other contest is there from the start. */
const NEXT: Contest = {
  id: "contest-demo-2",
  title: "Demo Contest 2",
  tasks: [
    {
      label: "A",
      title: "Sum",
      samples: [
        ["1 2", "3"],
        ["-5 5", "0"],
      ],
    },
    {
      label: "B",
      title: "Reversed Words",
      samples: [
        ["to be or not", "not or be to"],
        ["hello", "hello"],
      ],
    },
  ],
};

const TEMPLATE = "n = int(input())\n";

function contestUrl({ id }: Contest): string {
  return `https://atcoder.jp/contests/${id}`;
}

function taskId({ id }: Contest, label: string): string {
  return `${id}_${label.toLowerCase()}`;
}

const WRONG_TABLE = `n = int(input())
for i in range(1, n + 1):
    # This is wrong for 7 times 8.
    print(*(54 if (i, j) == (7, 8) else i * j for j in range(1, n + 1)))
`;

const FILES: Record<string, string> = {
  "contest-demo/a/task.md": "Print twice the integer N.\n",
  "contest-demo/b/task.md": "Print the length of the longest run of the same letter in S.\n",
  "contest-demo/c/task.md":
    'Given H, W and H lines of a maze, print the fewest steps through "." from the\ntop left to the bottom right, or -1 if there is no way.\n',
  "contest-demo/a/main.py": "n = int(input())\nprint(n * 2)\n",
  "contest-demo/a/wrong.py":
    "# This wraps around like 32-bit integers.\nn = int(input())\nprint((n * 2 + 2**31) % 2**32 - 2**31)\n",
  "contest-demo/a/slow.py": "n = int(input())\nwhile True:\n    n += 1\n",
  "contest-demo/a/gen.py":
    "import random\nimport sys\n\nrandom.seed(int(sys.argv[1]))\nprint(random.randint(0, 2 * 10**9))\n",
  "table/wrong.py": WRONG_TABLE,
  "library/fenwick_tree.py": `class FenwickTree:
    """Adds to an element, and sums up a prefix."""

    def __init__(self, n: int) -> None:
        self.data = [0] * (n + 1)

    def add(self, i: int, x: int) -> None:
        i += 1
        while i < len(self.data):
            self.data[i] += x
            i += i & -i

    def sum(self, end: int) -> int:
        total = 0
        while end > 0:
            total += self.data[end]
            end -= end & -end
        return total
`,
  "library/union_find.py": `class UnionFind:
    def __init__(self, n: int) -> None:
        self.parent = list(range(n))

    def find(self, x: int) -> int:
        while self.parent[x] != x:
            self.parent[x] = self.parent[self.parent[x]]
            x = self.parent[x]
        return x

    def unite(self, x: int, y: int) -> None:
        self.parent[self.find(x)] = self.find(y)
`,
  "library/verify/fenwick_tree.test.py": `# verification-helper: PROBLEM https://onlinejudge.u-aizu.ac.jp/problems/DSL_2_B
from fenwick_tree import FenwickTree

n, q = map(int, input().split())
tree = FenwickTree(n)
for _ in range(q):
    kind, x, y = map(int, input().split())
    if kind == 0:
        tree.add(x - 1, y)
    else:
        print(tree.sum(y) - tree.sum(x - 1))
`,
  "library/verify/table_wrong.test.py": `# verification-helper: LOCALCASE ./table\n${WRONG_TABLE}`,
  "library/verify/union_find.test.py": `# verification-helper: PROBLEM https://onlinejudge.u-aizu.ac.jp/problems/DSL_1_A
from union_find import UnionFind

n, q = map(int, input().split())
sets = UnionFind(n)
for _ in range(q):
    kind, x, y = map(int, input().split())
    if kind == 0:
        sets.unite(x, y)
    else:
        print(int(sets.find(x) == sets.find(y)))
`,
  ".config/tj/config.toml": 'template = "python"\ntask_choice = "all"\n',
  ".config/tj/templates/python/template.json":
    '{"task": {"program": ["main.py"], "submit": "main.py"}}\n',
  ".config/tj/templates/python/main.py": TEMPLATE,
  // The pages accept any credential.
  ".local/share/tj/session.json": '{"atcoder": "demo", "yukicoder": null}\n',
};

/** Creates the files, with the pages where `src/testing/offline.rs` looks for them. */
export function createFiles(): FileTree {
  const files = new FileTree();
  const encoder = new TextEncoder();
  const write = (path: string, text: string) => files.write(path, encoder.encode(text));
  for (const [path, text] of Object.entries(FILES)) {
    write(`${HOME}/${path}`, text);
  }
  for (const [name, text] of Object.entries(RECORDINGS)) {
    write(`${HOME}/recordings/${name}`, text);
  }
  // This is what `tj new contest-demo` creates, with statements, and solutions for the first task.
  write(`${HOME}/${DEMO.id}/contest.acc.json`, `${JSON.stringify(project(DEMO), null, 2)}\n`);
  for (const { label, samples } of DEMO.tasks) {
    const dir = `${HOME}/${DEMO.id}/${label.toLowerCase()}`;
    if (!files.isFile(`${dir}/main.py`)) {
      write(`${dir}/main.py`, TEMPLATE);
    }
    for (const [i, [input, output]] of samples.entries()) {
      write(`${dir}/tests/sample-${i + 1}.in`, `${input}\n`);
      write(`${dir}/tests/sample-${i + 1}.out`, `${output}\n`);
    }
  }
  for (const n of [3, 9]) {
    const numbers = Array.from({ length: n }, (_, i) => i + 1);
    const table = numbers.map((i) => `${numbers.map((j) => i * j).join(" ")}\n`);
    for (const dir of ["table/test", "library/verify/table"]) {
      write(`${HOME}/${dir}/${n}.in`, `${n}\n`);
      write(`${HOME}/${dir}/${n}.out`, table.join(""));
    }
  }
  for (const [url, text] of Object.entries(pages())) {
    write(`/pages/${url.replace(/[^a-zA-Z0-9]/gu, "_")}`, text);
  }
  // `tj` only looks whether it exists.
  write("/bin/python3", "");
  files.createDirectory("/tmp");
  return files;
}

/** Returns the content of `contest.acc.json` when every task is added. */
function project(contest: Contest): object {
  const url = contestUrl(contest);
  return {
    contest: { id: contest.id, title: contest.title, url },
    tasks: contest.tasks.map(({ label, title }) => ({
      id: taskId(contest, label),
      label,
      title,
      url: `${url}/tasks/${taskId(contest, label)}`,
      directory: { path: label.toLowerCase(), submit: "main.py", testdir: "tests" },
    })),
  };
}

function contestPages(contest: Contest): Record<string, string> {
  const url = contestUrl(contest);
  const rows = contest.tasks.map(({ label, title }) => {
    const link = `<a href='/contests/${contest.id}/tasks/${taskId(contest, label)}'>`;
    return `<tr><td>${link}${label}</a></td><td>${link}${title}</a></td></tr>`;
  });
  const found: Record<string, string> = {
    [url]: `<title>${contest.title} - AtCoder</title>`,
    [`${url}/tasks`]: `<div id='main-div'><table><tbody>${rows.join("")}</tbody></table></div>`,
  };
  for (const { label, samples } of contest.tasks) {
    const parts = samples.map(
      ([input, output], i) =>
        `<h3>Sample Input ${i + 1}</h3><pre>${input}\n</pre>` +
        `<h3>Sample Output ${i + 1}</h3><pre>${output}\n</pre>`,
    );
    found[`${url}/tasks/${taskId(contest, label)}`] =
      `<div id='task-statement'>${parts.join("")}</div>`;
  }
  return found;
}

function pages(): Record<string, string> {
  const found = { ...contestPages(DEMO), ...contestPages(NEXT) };
  for (const [problem, cases] of [
    ["DSL_2_B", rangeSums()],
    ["DSL_1_A", disjointSets()],
  ] as const) {
    const headers = cases.map((_, i) => ({ serial: i + 1, name: `case-${i + 1}` }));
    found[`${AOJ}/${problem}/header`] = JSON.stringify({ headers });
    for (const [i, [input, output]] of cases.entries()) {
      found[`${AOJ}/${problem}/${i + 1}/in`] = input;
      found[`${AOJ}/${problem}/${i + 1}/out`] = output;
    }
  }
  // Only users with a login can see it.
  found["https://atcoder.jp/contests/abc001/submit"] = "";
  // As outside of contests, tj leaves submitting to the browser.
  found[`${contestUrl(DEMO)}/submit`] = "<div class='cf-turnstile'></div>";
  found["https://atcoder.jp/settings/fav"] =
    `<ul id='user-nav-tabs'><li><a href='/users/me'>Profile</a></li></ul><script>var favs = ["alice", "bob"];</script>`;
  found[`${contestUrl(DEMO)}/standings/json`] = JSON.stringify(standings());
  found["https://data.ac-predictor.com/contest-details.json"] = JSON.stringify([
    {
      contestScreenName: DEMO.id,
      contestType: "algorithm",
      startTime: 1_682_769_600,
      ratedrange: [-10_000, 1999],
    },
  ]);
  found[`https://data.ac-predictor.com/aperfs/${DEMO.id}.json`] = JSON.stringify({
    alice: 1500,
    dave: 1300,
    frank: 1100,
    me: 900,
    bob: 600,
    victor: 200,
  });
  found["https://kenkoooo.com/atcoder/atcoder-api/v3/user/submissions"] = JSON.stringify(history());
  return found;
}

/** Returns the same numbers from 0 to `end - 1` each time. */
function random(seed: number): (end: number) => number {
  let state = seed;
  return (end) => {
    state = (Math.imul(state, 1_103_515_245) + 12_345) & 0x7f_ff_ff_ff;
    return (state >> 8) % end;
  };
}

const SIZES = [
  [3, 5],
  [10, 100],
  [500, 2000],
] as const;

function rangeSums(): Case[] {
  return SIZES.map(([n, q], seed) => {
    const next = random(seed + 1);
    const values = new Array<number>(n).fill(0);
    const [input, output] = [[`${n} ${q}`], [] as number[]];
    for (let i = 0; i < q; i++) {
      const x = next(n);
      if (i % 2 === 0) {
        const added = next(1000);
        values[x] = (values[x] ?? 0) + added;
        input.push(`0 ${x + 1} ${added}`);
      } else {
        const end = x + 1 + next(n - x);
        input.push(`1 ${x + 1} ${end}`);
        output.push(values.slice(x, end).reduce((a, b) => a + b, 0));
      }
    }
    return [`${input.join("\n")}\n`, `${output.join("\n")}\n`];
  });
}

function disjointSets(): Case[] {
  return SIZES.map(([n, q], seed) => {
    const next = random(seed + 10);
    let groups = Array.from({ length: n }, (_, i) => i);
    const [input, output] = [[`${n} ${q}`], [] as number[]];
    for (let i = 0; i < q; i++) {
      const [x, y] = [next(n), next(n)];
      const isQuery = i % 3 === 2;
      input.push(`${Number(isQuery)} ${x} ${y}`);
      if (isQuery) {
        output.push(Number(groups[x] === groups[y]));
      } else {
        const [from, to] = [groups[x], groups[y] ?? 0];
        groups = groups.map((group) => (group === from ? to : group));
      }
    }
    return [`${input.join("\n")}\n`, `${output.join("\n")}\n`];
  });
}

/** Creates standings where each user is slower than the last. */
function standings(): object {
  const users = [
    "carol",
    "alice",
    "dave",
    "erin",
    "frank",
    "me",
    "grace",
    "bob",
    "heidi",
    "victor",
  ];
  const score = (points: number, minutes: number) => ({
    Score: points * 100,
    Elapsed: minutes * 61_000_000_000,
    Penalty: 0,
  });
  const rows = users.map((user, i) => {
    const solved = DEMO.tasks.slice(0, i < 6 ? 3 : 2);
    const results = solved.map(({ label }, j) => [
      taskId(DEMO, label),
      score(100 * (j + 1), (i + 1) * (j + 1)),
    ]);
    const total = solved.reduce((sum, _, j) => sum + 100 * (j + 1), 0);
    return {
      Rank: i + 1,
      UserScreenName: user,
      IsRated: true,
      Rating: 2400 - 200 * i,
      TaskResults: Object.fromEntries(results),
      TotalResult: score(total, (i + 1) * solved.length),
    };
  });
  const tasks = DEMO.tasks.map(({ label }) => ({
    Assignment: label,
    TaskScreenName: taskId(DEMO, label),
  }));
  return { Fixed: true, TaskInfo: tasks, StandingsData: rows };
}

function history(): object[] {
  const now = Math.floor(Date.now() / 1000);
  const solved: [days: number, contest: string, tasks: string][] = [
    [14, "abc299", "abcd"],
    [12, "arc160", "a"],
    [7, "abc300", "abcde"],
    [5, "abc200", "ef"],
    [0, "abc301", "abc"],
  ];
  return solved.flatMap(([days, contest, tasks]) =>
    [...tasks].map((task, i) => ({
      id: days * 100 + i,
      epoch_second: now - days * DAY,
      problem_id: `${contest}_${task}`,
      contest_id: contest,
      result: "AC",
    })),
  );
}
