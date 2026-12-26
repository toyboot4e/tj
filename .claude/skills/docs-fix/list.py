"""Prints every docstring, or every other comment, with the code that it describes."""

import argparse
import json
import pathlib
import subprocess

RULE = """
id: comments
language: rust
rule:
  any:
    - kind: line_comment
    - kind: block_comment
"""
DOC_MARKERS = ("///", "//!", "/**", "/*!")


def main() -> None:
    """Prints the comments in order, one block at a time."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=["docs", "comments"])
    parser.add_argument("paths", nargs="*", default=["src", "tests", "examples"])
    args = parser.parse_args()

    command = ["ast-grep", "scan", "--inline-rules", RULE, "--json=compact", *args.paths]
    output = subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout
    comments: dict[str, dict[int, int]] = {}
    for match in json.loads(output):
        text = match["text"].rstrip("\n")
        is_doc = text.startswith(DOC_MARKERS) and not text.startswith("////")
        if is_doc == (args.kind == "docs"):
            line = match["range"]["start"]["line"]
            comments.setdefault(match["file"], {})[line] = text.count("\n") + 1

    for file, heights in sorted(comments.items()):
        lines = pathlib.Path(file).read_text(encoding="utf-8").splitlines()
        end = 0
        for start in sorted(heights):
            if start < end:
                continue
            end = start
            while end in heights:
                end += heights[end]
            # Attributes come between a docstring and its item.
            while end < len(lines) and lines[end].lstrip().startswith(("#[", ")]")):
                end += 1
            print(f"{file}:{start + 1}", *lines[start : end + 1], "", sep="\n")


main()
