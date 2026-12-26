"""Runs Python programs one after another in the same interpreter."""

from __future__ import annotations

import contextlib
import importlib
import json
import os
import runpy
import sys
import traceback
from pathlib import Path
from typing import TYPE_CHECKING, NoReturn

if TYPE_CHECKING:
    from collections.abc import Iterable

sys.dont_write_bytecode = True
BUILTIN_MODULES = set(sys.modules)
BUILTIN_PATH = list(sys.path)
RECURSION_LIMIT = sys.getrecursionlimit()


def open_streams() -> None:
    """Replaces the streams, as the last program may have closed them."""
    sys.stdin = open(0, encoding="utf-8", closefd=False)  # noqa: SIM115
    sys.stdout = open(1, "w", encoding="utf-8", closefd=False)  # noqa: SIM115
    sys.stderr = open(  # noqa: SIM115
        2, "w", encoding="utf-8", closefd=False, errors="backslashreplace", buffering=1
    )


def flush() -> None:
    """Writes what the streams still hold."""
    for stream in (sys.stdout, sys.stderr):
        with contextlib.suppress(OSError, ValueError):
            stream.flush()


def fail(message: str) -> NoReturn:
    """Ends the program like Python does if it cannot start it."""
    print(f"python3: {message}", file=sys.stderr)
    raise SystemExit(2)


def read_script(script: str) -> bytes | str:
    """Reads a program from a file or stdin."""
    if script == "-":
        return str(sys.stdin.read())
    try:
        return Path(script).read_bytes()
    except OSError as error:
        fail(f"can't open file '{script}': {error.strerror}")


def start(args: list[str]) -> None:
    """Runs what the arguments of Python ask for."""
    path = [entry for entry in os.environ.get("PYTHONPATH", "").split(":") if entry]
    match args:
        case ["-c", code, *rest]:
            sys.argv = ["-c", *rest]
            sys.path[:] = ["", *path, *BUILTIN_PATH]
            exec(compile(code, "<string>", "exec"), {"__name__": "__main__"})  # noqa: S102
        case ["-m", module, *rest]:
            sys.argv = [module, *rest]
            sys.path[:] = ["", *path, *BUILTIN_PATH]
            runpy.run_module(module, run_name="__main__", alter_sys=True)
        case ["-V" | "--version", *_]:
            print("Python", sys.version.split()[0])
        case [script, *rest] if script == "-" or not script.startswith("-"):
            sys.argv = [script, *rest]
            sys.path[:] = [str(Path(script).resolve().parent), *path, *BUILTIN_PATH]
            source = read_script(script)
            variables = {"__name__": "__main__", "__file__": script, "__builtins__": __builtins__}
            exec(compile(source, script, "exec"), variables)  # noqa: S102
        case []:
            fail("the interactive mode is not available here")
        case _:
            fail(f"unsupported option: {args[0]}")


def show_error(error: BaseException) -> None:
    """Prints a traceback without the frames of this file, which come first."""
    frame = error.__traceback__
    while frame and frame.tb_frame.f_code.co_filename == run.__code__.co_filename:
        frame = frame.tb_next
    traceback.print_exception(type(error), error, frame, file=sys.stderr)


def run(args: Iterable[str], env: str, directory: str) -> int:
    """Runs a program with its environment as JSON, and returns the exit status."""
    open_streams()
    for name in set(sys.modules) - BUILTIN_MODULES:
        del sys.modules[name]
    importlib.invalidate_caches()
    sys.setrecursionlimit(RECURSION_LIMIT)
    os.environ.clear()
    os.environ.update(json.loads(env))
    os.chdir(directory)
    status = 1
    try:
        start(list(args))
        status = 0
    except SystemExit as error:
        if error.code is None or isinstance(error.code, int):
            status = (error.code or 0) & 0xFF
        else:
            print(error.code, file=sys.stderr)
    except BaseException as error:  # noqa: BLE001
        show_error(error)
    flush()
    return status


# The page takes the value of the last expression.
run  # noqa: B018
