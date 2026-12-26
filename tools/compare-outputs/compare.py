"""Checks that tj and oj accept the same outputs, in every mode and with random tolerances."""

import argparse
import json
import logging
import pathlib
import random
import re
import subprocess
import sys

from onlinejudge_command.output_comparators import CompareMode
from onlinejudge_command.subcommand.test import build_match_function

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
SHOWN = 20

ERRORS = [None, None, 0.0, 1e-9, 1e-6, 1e-3, 0.5, 1.0, 2.0]
SPACES = [*"   \n\n\t\r\v\f\0\x85\xa0", "\r\n", "  ", "\n\n"]
TOKENS = """
0 -0 +0 1 +1 -1 01 1. .5 . 1.0 1.0005 1.001 0.999 1e0 1E0 1e 1e-3 1e-6 1e-7 1000 1001 1e3 1_000 1__0
_1 1e400 -1e400 1e-400 1e308 -1e308 inf -inf +inf INF Infinity infinity infinit nan -nan NaN nan(1)
0x1 1f 1,0 1d0 Yes yes No a
"""
WORDS = [*TOKENS.split(), "\xff", "1\xff", "\xc2\xb2", "\xd9\xa1"]

type Case = tuple[str, float | None, str, str]


def generate(rng: random.Random) -> Case:
    """Returns a short case whose outputs are often almost the same."""
    # Alternates between words and spaces, and either may be missing.
    actual = []
    for _ in range(rng.randint(0, 4)):
        actual += [rng.choice(WORDS), rng.choice(SPACES)]
    if rng.randrange(5) == 0:
        actual.insert(0, rng.choice(SPACES))
    expected = actual.copy()
    for _ in range(rng.randint(0, 2)):
        i = rng.randint(0, len(expected))
        match rng.randrange(4):
            case 0:
                expected.insert(i, rng.choice(SPACES))
            case 1:
                del expected[i : i + 1]
            case _:
                if i < len(expected):
                    expected[i] = rng.choice(SPACES if expected[i] in SPACES else WORDS)
    if rng.randrange(3) == 0:
        expected = [near(rng, word) for word in expected]
    if rng.randrange(2) == 0:
        actual, expected = expected, actual
    mode = str(rng.choice(list(CompareMode)).value)
    return mode, rng.choice(ERRORS), "".join(actual), "".join(expected)


def near(rng: random.Random, word: str) -> str:
    """Moves a number to about the edge of a tolerance."""
    if not re.fullmatch(r"-?[0-9.]*[0-9]", word):
        return word
    x = float(word)
    error = rng.choice(ERRORS) or 0.0
    return repr(x + rng.choice([-1, 1]) * error * max(1.0, abs(x)) * rng.choice([0.999, 1, 1.001]))


def is_intended(case: Case, *, ours: bool) -> bool:
    """Tells whether tj differs on purpose."""
    _, error, actual, expected = case
    # `float` of Python reads `1_000`, which no judge does.
    return not ours and error is not None and bool(re.search(r"[0-9]_[0-9]", actual + expected))


def oj_accepts(case: Case) -> bool:
    """Runs the comparison of `oj test`."""
    mode, error, actual, expected = case
    match_function = build_match_function(
        compare_mode=CompareMode(mode),
        error=error,
        judge_command=None,
        silent=True,
        test_input_path=pathlib.Path(),
        test_output_path=None,
    )
    return bool(match_function(actual.encode("latin-1"), expected.encode("latin-1")))


def main() -> None:
    """Compares the tools, and fails if they differ."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--count", type=int, default=300_000)
    parser.add_argument("--seed", type=int, help="[default: random]")
    args = parser.parse_args()
    seed = random.randrange(2**32) if args.seed is None else args.seed  # noqa: S311
    rng = random.Random(seed)  # noqa: S311
    # It warns about every output that another mode accepts.
    logging.disable(logging.WARNING)

    cases = [generate(rng) for _ in range(args.count)]
    theirs = [oj_accepts(case) for case in cases]
    ours = json.loads(
        subprocess.run(
            ["cargo", "run", "--quiet", "--example", "compare-outputs"],  # noqa: S607
            cwd=ROOT,
            check=True,
            input=json.dumps(cases).encode(),
            stdout=subprocess.PIPE,
        ).stdout,
    )

    different = [
        (case, our) for case, our, their in zip(cases, ours, theirs, strict=True) if our != their
    ]
    surprises = {case: our for case, our in different if not is_intended(case, ours=our)}
    print(
        f"seed {seed}: {len(cases)} cases, {sum(theirs)} that oj accepts, "
        f"{len(different)} differences, {len(surprises)} not intended",
    )
    shortest = sorted(surprises.items(), key=lambda item: len(item[0][2] + item[0][3]))
    for (mode, error, actual, expected), our in shortest[:SHOWN]:
        accepting = "tj" if our else "oj"
        print(f"only {accepting} accepts: {mode}, error {error}, {actual!r} for {expected!r}")
    sys.exit(bool(surprises))


if __name__ == "__main__":
    main()
