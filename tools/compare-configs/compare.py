"""Checks that tj plans the same as oj-verify, on random config files and sources.

A plan is what a tool finds, with which attributes, how it builds and runs it, and what it depends
on. Nothing is built or run, except for the preprocessor of C++. Files that oj-verify cannot verify
may do anything in tj.
"""

import argparse
import concurrent.futures
import contextlib
import json
import logging
import os
import pathlib
import random
import re
import shutil
import subprocess
import sys
import tempfile
from collections.abc import Iterator
from typing import Any
from unittest import mock

import onlinejudge_verify.config
from onlinejudge_verify import utils
from onlinejudge_verify.languages import list as languages
from onlinejudge_verify.languages.cplusplus import CPlusPlusLanguage

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
TEMP = pathlib.Path(".temp")
CONFIG = pathlib.Path(".verify-helper/config.toml")
SHOWN = 10
COMPILERS = ["g++", "clang++", "g++-12", "my-clang++", "c++"]

URL = "https://judge.yosupo.jp/problem/aplusb"
EXTENSIONS = "cpp cpp hpp cc h nim nim py hs hs rb ruby go java java awk txt".split()  # noqa: SIM905
# oj-verify ignores `hs`.
SECTIONS = sorted({*EXTENSIONS, "haskell", "python", "rust", "golang"} - {"hs"})
NAMES = ["a.test.{}", "A_test.{}", "a.{}", "a.test.x.{}", "test.{}", "a_test.test.{}", "a.Test.{}"]
DIRECTORIES = ["", "", "", "sub/", "sub/deep/", ".hidden/", "target/"]
TEMPLATES = [
    "run {path}",
    "run {basedir}/{path}",
    "run -I{basedir} -o {tempdir}/a.out {path}",
    "{tempdir}/a.out",
    "env X={{}} 'run it' {path}",
    "sh -c 'run {path} | cat'",
    'run "a \\" b" a\\ b {path}',
    "run {path} # comment",
    "run a#b {path}",
    "run '' {path}",
    "run {unknown}",
    "run {path",
    "run '{path}",
    "",
]
LISTS = ["echo lib.txt", "printf 'lib.txt\\n{path}\\n'", "echo {basedir}/lib.txt", "false"]
FLAGS = [[], ["-O2"], ["-DX=1", "-O2"], ["-d:release", "--opt:speed"], ["-DIGNORE"], ["-DY={x} z"]]
COMMENTS = [
    f"verification-helper: PROBLEM {URL}",
    f"verify-helper: PROBLEM {URL}",
    f"verification-helper:PROBLEM\t{URL}  ",
    f"verification-helper:   PROBLEM   {URL} x",
    f"xverification-helper: PROBLEM {URL}",
    f"-verification-helper: PROBLEM {URL}",
    f"verification-helper : PROBLEM {URL}",
    f"Verification-Helper: PROBLEM {URL}",
    "verification-helper: PROBLEM",
    "verification-helper: ERROR 1e-6",
    "verification-helper: ERROR 1e-3 */",
    "verification-helper: IGNORE",
    "verification-helper: IGNORE_IF_GCC",
    "verification-helper: IGNORE_IF_CLANG",
    "verification-helper: UNKNOWN x",
    "verification-helper: problem x",
    "\u3042",
    "",
]
MACROS = [
    f'#define PROBLEM "{URL}"',
    f"#define PROBLEM {URL}",
    "#define PROBLEM",
    "#define ERROR 1e-6",
    '#define ERROR "1e-6"',
    "#define IGNORE",
    "#ifdef __clang__\n#define IGNORE\n#endif",
    '#include "lib.hpp"',
    '#include "sub/lib.hpp"',
]
IMPORTS = {
    "nim": ["import lib", "import sub/lib", 'include "lib.nim"', "from lib import x"],
    "py": ["import lib", "from sub import lib"],
}
NEWLINES = ["\n", "\n", "\n", "\r\n"]

CACHED = [
    value
    for name, module in sys.modules.items()
    if name.startswith("onlinejudge_verify.")
    for value in vars(module).values()
    if hasattr(value, "cache_clear")
]

type Config = list[tuple[str, str]]
type Files = dict[str, str]
type Case = tuple[Config, Files]
type Plan = dict[str, Any]
type Failure = tuple[Case, list[str]]


def generate(rng: random.Random) -> Case:
    """Returns a config file as sections with their lines, and sources."""
    names = rng.sample(EXTENSIONS, rng.randint(1, 2))
    # Settings matter only for the languages of the files.
    aliases = {"hs": "haskell", "rb": "ruby", "py": "python", "go": "golang"}
    sections = [*names, *(aliases.get(name, name) for name in names), rng.choice(SECTIONS)]
    chosen = sorted(set(rng.sample(sections, rng.randint(0, 3))) - {"hs"})
    config = [entry for section in chosen for entry in generate_section(rng, section)]
    files = {
        rng.choice(DIRECTORIES) + rng.choice(NAMES).format(name): generate_source(rng, name)
        for name in names
        for _ in range(rng.randint(1, 2))
    }
    return config, files


def generate_section(rng: random.Random, section: str) -> Iterator[tuple[str, str]]:
    """Yields tables of the config file."""
    fields = {
        "compile": TEMPLATES,
        "execute": TEMPLATES,
        "list_dependencies": LISTS,
        "bundle": ["false"],
        "unknown": ["x"],
    }
    if section in {"cpp", "nim"} and rng.randrange(5):
        fields = {"unknown": ["x"]}
    lines = [
        f"{field} = {json.dumps(rng.choice(values))}"
        for field, values in fields.items()
        if rng.randrange(2)
    ]
    yield f"[languages.{section}]", "\n".join(lines)
    if section not in {"cpp", "nim"} and rng.randrange(8):
        return
    for _ in range(rng.randint(0, 2)):
        environment = {
            "CXX": rng.choice(COMPILERS),
            "CXXFLAGS": rng.choice(FLAGS),
            "compile_to": rng.choice(["c", "cpp", "js"]),
            "NIMFLAGS": rng.choice(FLAGS),
        }
        # Most environments are for the right language.
        used = {"cpp": ["CXX", "CXXFLAGS"], "nim": ["compile_to", "NIMFLAGS"]}.get(section, [])
        lines = [
            f"{key} = {json.dumps(value)}"
            for key, value in environment.items()
            if rng.randrange(4) >= (1 if key in used else 3)
        ]
        yield f"[[languages.{section}.environments]]", "\n".join(lines)


def generate_source(rng: random.Random, extension: str) -> str:
    """Returns lines that at least one of the tools may read."""
    marker = "//" if extension in {"cpp", "hpp", "cc", "h", "go", "java"} else "#"
    comments = [f"{marker} {comment}" for comment in COMMENTS]
    lines = [comments[0]] if rng.randrange(2) else []
    if extension in {"cpp", "hpp", "cc", "h"} and rng.randrange(2):
        lines = rng.choices(MACROS, k=rng.randint(1, 3))
    else:
        lines += rng.choices(comments, k=rng.randint(0, 2))
    if extension in IMPORTS and rng.randrange(2):
        lines.append(rng.choice(IMPORTS[extension]))
    newline = rng.choice(NEWLINES)
    return newline.join(lines) + rng.choice(["", newline])


def write(directory: pathlib.Path, case: Case) -> None:
    """Creates a project."""
    config, files = case
    libraries = ["lib.hpp", "sub/lib.hpp", "lib.nim", "sub/lib.nim", "lib.py", "sub/lib.py"]
    config_text = "\n".join(f"{header}\n{body}" for header, body in config)
    contents = {**dict.fromkeys([*libraries, "lib.txt"], ""), **files, str(CONFIG): config_text}
    for name, content in contents.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content.encode())
    (directory / TEMP).mkdir()


def plan_oj_verify(directory: pathlib.Path, paths: list[str]) -> dict[str, Plan] | None:
    """Does the same as `main.rs` with the modules of oj-verify."""
    with contextlib.chdir(directory):
        # Both are loaded once per process.
        onlinejudge_verify.config._loaded_config = None  # noqa: SLF001
        languages._dict = None  # noqa: SLF001
        onlinejudge_verify.config.set_config_path(CONFIG)
        # Projects have files with the same relative paths.
        for cached in CACHED:
            cached.cache_clear()
        try:
            found = {str(path) for path in utils.iterate_verification_files()}
        except Exception:  # noqa: BLE001 - it raises whatever happens inside
            return None
        return {
            path: {"is_found": path in found, "targets": targets(pathlib.Path(path))}
            for path in paths
        }


def targets(path: pathlib.Path) -> list[Plan] | None:
    """Follows `onlinejudge_verify.verify.verify_file` without running anything."""
    basedir = pathlib.Path.cwd()
    try:
        language = languages.get(path)
        attributes = language.list_attributes(path, basedir=basedir)
        if isinstance(language, CPlusPlusLanguage) and "*NOT_SPECIAL_COMMENTS*" in attributes:
            environments = unignored_environments(language, path, basedir)
        elif "IGNORE" in attributes:
            environments = []
        else:
            environments = language.list_environments(path, basedir=basedir)
        if not environments:
            return []
        if "PROBLEM" not in attributes:
            return None
        plans = []
        for environment in environments:
            with mock.patch("subprocess.check_call") as check_call:
                environment.compile(path, basedir=basedir, tempdir=TEMP)
            commands = [call.args[0] for call in check_call.call_args_list]
            execute = environment.get_execute_command(path, basedir=basedir, tempdir=TEMP)
            if not all([*commands, execute]):
                # Nothing can run an empty command.
                return None
            plans.append(
                {
                    "problem": attributes["PROBLEM"],
                    "error": attributes.get("ERROR"),
                    "compile": commands[0] if commands else None,
                    "execute": execute,
                },
            )
    except Exception:  # noqa: BLE001 - it raises whatever happens inside
        return None
    try:
        files = language.list_dependencies(path, basedir=basedir)
        dependencies = [str(basedir / file) for file in files]
    except Exception:  # noqa: BLE001 - it raises whatever happens inside
        dependencies = None
    return [{**plan, "dependencies": dependencies} for plan in plans]


def unignored_environments(
    language: CPlusPlusLanguage,
    path: pathlib.Path,
    basedir: pathlib.Path,
) -> list[Any]:
    """Lists the environments whose own macros don't have `IGNORE`.

    With `IGNORE` in one environment, oj-verify also skips the others with the same kind of
    compiler. tj verifies those on purpose.
    """

    def is_ignored(environment: Any) -> bool:  # noqa: ANN401
        config = {"CXX": str(environment.CXX), "CXXFLAGS": environment.CXXFLAGS}
        alone = CPlusPlusLanguage(config={"environments": [config]})
        return "IGNORE" in alone.list_attributes(path, basedir=basedir)

    environments = language._list_environments()  # noqa: SLF001
    return [environment for environment in environments if not is_ignored(environment)]


def normalize(plan: Plan, path: str, directory: pathlib.Path) -> Plan:
    """Removes what differs on purpose from the commands."""

    def clean(argv: object) -> list[str]:
        words = [str(word) for word in argv] if isinstance(argv, list) else []
        return [
            word.replace(f"{directory}/", "").replace(str(directory), "{basedir}") for word in words
        ]

    compile_, execute = clean(plan["compile"]), clean(plan["execute"])
    match pathlib.Path(path).suffix:
        case ".py":
            # oj-verify writes a script that sets `$PYTHONPATH`, as `env` does for tj.
            compile_, execute = [], ["python"]
        case ".java":
            # oj-verify leaves the classes next to the sources.
            if ".test." in path:
                # No class can have such a name, so these work only in tj.
                compile_, execute = [], []
            else:
                compile_, execute = ["javac", compile_[-1]], ["java", execute[-1]]
        case ".nim":
            compile_ = [
                re.sub(r"^--nimcache:.*", "--nimcache", word)
                for word in compile_
                if word not in {"--opt:speed", "--hints:off"}
            ]
        case ".cpp" | ".hpp" | ".cc" | ".h":
            compile_ = [word for word in compile_ if word != "-g"]
        case _:
            pass
    # Without a command to compile, oj-verify runs this.
    if compile_ == ["echo"]:
        compile_ = []
    return {
        "problem": plan["problem"],
        "error": plan["error"],
        "compile": compile_,
        "execute": execute,
    }


def compare(directory: pathlib.Path, ours: Plan | None, theirs: Plan | None) -> Iterator[str]:
    """Yields what tj does differently from oj-verify."""
    if theirs is None:
        return
    if ours is None:
        yield "only tj cannot read the config file"
        return
    for path, their in theirs.items():
        if their["targets"] is not None:
            differences = compare_file(directory, path, ours["Ok"][path], their)
            yield from (f"{path}: {difference}" for difference in differences)


def compare_file(directory: pathlib.Path, path: str, our: Plan, their: Plan) -> Iterator[str]:
    """Yields the differences in a file that oj-verify can verify or ignores."""
    if their["is_found"] and not our["is_found"]:
        yield "only oj-verify finds it"
    if our["is_found"] and not their["is_found"] and not is_found_on_purpose(path):
        yield "only tj finds it"
    if our["targets"] is None:
        # tj may need a complete config even for files with `IGNORE`.
        if their["targets"]:
            yield "only tj fails"
        return
    ours, theirs = (
        [normalize(plan, path, directory) for plan in side["targets"]] for side in (our, their)
    )
    if ours != theirs:
        yield f"\n    tj        {ours}\n    oj-verify {theirs}"
    elif missing := missing_dependencies(directory / path, our, their):
        yield f"tj misses dependencies: {missing}"


def is_found_on_purpose(path: str) -> bool:
    """Tells whether tj accepts more names on purpose."""
    return path.endswith((".java", ".nim")) and ".test." in path


def missing_dependencies(path: pathlib.Path, our: Plan, their: Plan) -> list[str]:
    """Lists the files whose changes only oj-verify notices. More of them only cost time."""

    def files(side: Plan) -> set[pathlib.Path]:
        plans = side["targets"]
        listed = [file for plan in plans for file in plan["dependencies"] or []]
        return {pathlib.Path(file).resolve() for file in listed}

    # Without the dependencies, tj verifies the file every time.
    if any(plan["dependencies"] is None for plan in our["targets"]):
        return []
    missing = files(their) - files(our) - {path.resolve()}
    return sorted(str(file) for file in missing if file.is_file())


def install_compilers(directory: pathlib.Path) -> None:
    """Puts the same compiler in `$PATH` under every name."""
    compiler = shutil.which("c++")
    if compiler is None:
        sys.exit("c++ not found")
    directory.mkdir()
    for name in COMPILERS:
        script = directory / name
        script.write_text(f'#!/bin/sh\nexec "{compiler}" "$@"\n')
        script.chmod(0o755)
    os.environ["PATH"] = f"{directory}{os.pathsep}{os.environ['PATH']}"


def check(root: pathlib.Path, cases: list[Case]) -> tuple[int, list[Failure]]:
    """Returns how many files oj-verify can verify, and the projects with differences."""
    logging.disable(logging.CRITICAL)
    root.mkdir()
    directories = [root / str(i) for i in range(len(cases))]
    for directory, case in zip(directories, cases, strict=True):
        write(directory, case)
    projects = [
        (str(directory), list(files))
        for directory, (_, files) in zip(directories, cases, strict=True)
    ]
    output = subprocess.run(
        [ROOT / "target/debug/examples/compare-configs"],
        check=True,
        input=json.dumps(projects).encode(),
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    ).stdout

    planned = 0
    failures = []
    for directory, case, ours in zip(directories, cases, json.loads(output), strict=True):
        theirs = plan_oj_verify(directory, list(case[1]))
        planned += sum(bool(file["targets"]) for file in (theirs or {}).values())
        if differences := list(compare(directory, ours, theirs)):
            failures.append((case, differences))
    return planned, failures


def main() -> None:
    """Compares the tools, and fails if they differ."""
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--count", type=int, default=1000)
    parser.add_argument("--seed", type=int, help="[default: random]")
    parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 1) // 2))
    args = parser.parse_args()
    seed = random.randrange(2**32) if args.seed is None else args.seed  # noqa: S311
    rng = random.Random(seed)  # noqa: S311

    subprocess.run(
        ["cargo", "build", "--quiet", "--example", "compare-configs"],  # noqa: S607
        cwd=ROOT,
        check=True,
    )
    # Both would replace the default compilers of oj-verify.
    for name in ("CXX", "CXXFLAGS"):
        os.environ.pop(name, None)

    cases = [generate(rng) for _ in range(args.count)]
    jobs = args.jobs
    with tempfile.TemporaryDirectory() as name:
        root = pathlib.Path(name).resolve()
        install_compilers(root / "bin")
        # Each project needs to be the current directory, so threads don't work.
        with concurrent.futures.ProcessPoolExecutor(jobs) as executor:
            shards = [cases[i::jobs] for i in range(jobs)]
            roots = [root / str(i) for i in range(jobs)]
            results = list(executor.map(check, roots, shards))
    planned = sum(count for count, _ in results)
    failures = [failure for _, found in results for failure in found]

    print(
        f"seed {seed}: {len(cases)} projects, {planned} files that oj-verify can verify, "
        f"{len(failures)} projects with differences",
    )
    for case, differences in sorted(failures, key=lambda failure: len(str(failure[0])))[:SHOWN]:
        config, files = case
        print("\n---", *(f"{header}\n{body}" for header, body in config), sep="\n")
        print(*(f"{path}: {source!r}" for path, source in files.items()), sep="\n")
        print(*(f"=> {difference}" for difference in differences), sep="\n")
    sys.exit(bool(failures) or planned == 0)


if __name__ == "__main__":
    main()
