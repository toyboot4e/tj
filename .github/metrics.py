"""Measures the size and speed of tj, and compares them with earlier commits."""

import argparse
import datetime as dt
import json
import os
import pathlib
import platform
import shlex
import statistics
import subprocess
import sys
import tempfile
import time

CASES = 50
ROUNDS = 15
CHARTED_COMMITS = 30
SUFFIX = ".exe" if platform.system() == "Windows" else ""
TITLES = {
    "size": "Executable size (MB)",
    "crates": "Dependencies (crates)",
    "startup": "`tj --version` (relative)",
    "test": f"`tj test` with {CASES} cases (relative)",
}
# How much a metric may grow in one step. Timings on shared runners are too noisy to fail on.
FAIL_ABOVE = {"size": 0.05}
WARN_ABOVE = {"startup": 0.25, "test": 0.25}


def main() -> None:
    """Runs a subcommand."""
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)

    command = commands.add_parser("measure", help="print the metrics of this machine as JSON")
    command.set_defaults(run=lambda _: print(json.dumps(measure(), indent=2)))

    command = commands.add_parser("report", help="add a commit to the history and compare it")
    command.add_argument("history", type=pathlib.Path, help="directory of the history")
    command.add_argument("commit")
    command.add_argument("measured", type=pathlib.Path, nargs="+", help="outputs of `measure`")
    command.set_defaults(run=report)

    args = parser.parse_args()
    args.run(args)


def measure() -> dict:
    """Builds tj and returns its metrics."""
    output("cargo", "build", "--locked", "--release")
    output("cargo", "build", "--locked", "--example", "stub")
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    tj = target / "release" / f"tj{SUFFIX}"
    stub = target / "debug" / "examples" / f"stub{SUFFIX}"

    tree = output("cargo", "tree", "--locked", "--edges=normal", "--prefix=none")
    crates = {line.removesuffix(" (*)") for line in tree.splitlines()}
    return {
        "platform": f"{platform.system()} {platform.machine()}",
        "image": os.environ.get("ImageVersion", "local"),  # noqa: SIM112
        "rustc": output("rustc", "--version").strip(),
        "size": round(tj.stat().st_size / 1e6, 3),
        "crates": len(crates) - 1,
        **measure_speed(tj, stub),
    }


def measure_speed(tj: pathlib.Path, stub: pathlib.Path) -> dict:
    """Times tj relative to bare runs of the stub, so that runners of different speed compare."""
    with tempfile.TemporaryDirectory() as directory:
        for i in range(CASES):
            for extension in ("in", "out"):
                pathlib.Path(directory, f"{i}.{extension}").write_text(f"{i}\n", encoding="utf-8")
        solution = shlex.join([stub.as_posix(), "cat"])
        test = [tj, "test", "--silent", "--directory", directory, "--command", solution]

        startup, tests = [], []
        for _ in range(ROUNDS):
            # They alternate, so that a slow moment of the machine affects both sides.
            bare = sum(seconds([stub, "cat"]) for _ in range(CASES)) / CASES
            startup.append(seconds([tj, "--version"]) / bare)
            tests.append(seconds(test) / CASES / bare)
    return {
        "startup": round(statistics.median(startup), 3),
        "test": round(statistics.median(tests), 3),
    }


def seconds(command: list) -> float:
    """Returns how long a command takes."""
    start = time.perf_counter()
    subprocess.run(command, check=True, input=b"1\n", capture_output=True)
    return time.perf_counter() - start


def output(*command: str) -> str:
    """Returns the output of a command."""
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout


def report(args: argparse.Namespace) -> None:
    """Prints a comparison with the last commit, and updates the history and its charts."""
    path = args.history / "history.jsonl"
    lines = path.read_text(encoding="utf-8").splitlines() if path.exists() else []
    # A commit that runs again replaces its record.
    history = [record for record in map(json.loads, lines) if record["commit"] != args.commit]
    measured = [json.loads(file.read_text(encoding="utf-8")) for file in args.measured]
    platforms = {metrics.pop("platform"): metrics for metrics in measured}
    previous = history[-1]["platforms"] if history else {}

    history.append(
        {
            "commit": args.commit,
            "date": dt.datetime.now(dt.UTC).isoformat(timespec="seconds"),
            "platforms": dict(sorted(platforms.items())),
        }
    )
    text = "".join(json.dumps(record) + "\n" for record in history)
    path.write_text(text, encoding="utf-8")
    (args.history / "README.md").write_text(charts(history), encoding="utf-8")

    if not compare(previous, history[-1]["platforms"]):
        sys.exit(1)


def compare(previous: dict, current: dict) -> bool:
    """Prints a table of changes, and returns whether they are within the limits."""
    passed = True
    print("| Platform |", " | ".join(TITLES.values()), "|")
    print("| --- |", " | ".join("---:" for _ in TITLES), "|")
    for name, metrics in current.items():
        cells = []
        for key, title in TITLES.items():
            old = previous.get(name, {}).get(key)
            if old is None:
                cells.append(f"{metrics[key]}")
                continue
            change = metrics[key] / old - 1
            cells.append(f"{metrics[key]} ({change:+.1%})")
            message = f"{name}: {title} changed from {old} to {metrics[key]} ({change:+.1%})"
            if change > FAIL_ABOVE.get(key, float("inf")):
                passed = False
                print(f"::error::{message}", file=sys.stderr)
            elif change > WARN_ABOVE.get(key, float("inf")):
                print(f"::warning::{message}", file=sys.stderr)
        print(f"| {name} |", " | ".join(cells), "|")
    return passed


def charts(history: list) -> str:
    """Returns a page of charts that GitHub renders."""
    parts = ["# Metrics\n\nCI writes this branch. All the records are in `history.jsonl`.\n"]
    for key, title in TITLES.items():
        parts.append(f"\n## {title}\n")
        for name in history[-1]["platforms"]:
            records = [record for record in history if name in record["platforms"]]
            records = records[-CHARTED_COMMITS:]
            commits = ", ".join(f'"{record["commit"][:7]}"' for record in records)
            values = ", ".join(str(record["platforms"][name][key]) for record in records)
            parts.append(
                f'\n```mermaid\nxychart-beta\n    title "{name}"\n'
                f"    x-axis [{commits}]\n    line [{values}]\n```\n"
            )
    return "".join(parts)


if __name__ == "__main__":
    main()
