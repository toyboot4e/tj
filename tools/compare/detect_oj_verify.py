"""Prints what oj-verify detects in each verification file, for `compare.ts`."""

import concurrent.futures
import json
import pathlib
import sys

from onlinejudge_verify import config, utils
from onlinejudge_verify.languages import list as languages

BASEDIR = pathlib.Path.cwd()


def detect(path: pathlib.Path) -> str | list[str | None]:
    """Returns the problem and the tolerance, unless the file is ignored or unreadable."""
    try:
        language = languages.get(path)
        attributes = language.list_attributes(path, basedir=BASEDIR)
        environments = language.list_environments(path, basedir=BASEDIR)
    except Exception:  # noqa: BLE001 - it raises whatever happens inside
        return "error"
    if "IGNORE" in attributes or not environments:
        return "ignored"
    return [attributes.get("PROBLEM"), attributes.get("ERROR")]


config.set_config_path(pathlib.Path(sys.argv[1]))
paths = sorted({p.resolve().relative_to(BASEDIR) for p in utils.iterate_verification_files()})
with concurrent.futures.ThreadPoolExecutor() as executor:
    results = executor.map(detect, paths)
    print(json.dumps([[str(path), result] for path, result in zip(paths, results, strict=True)]))
