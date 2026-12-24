#!/usr/bin/env python3
"""Runs cargo test and says how many tests passed, failed and were skipped.

    python scripts/test-totals.py --run cargo test --workspace --no-fail-fast
    python scripts/test-totals.py target/desktop-runs/<run>/*.log

Rust's harness counts a test that returns early as passed. Here a test that
could not run says "SKIPPED <name>: <why>" (arborclone_testdir::skipped) and is
taken out of the passed ones; ignored tests count as skipped too. With --run
the output is passed on as it comes, and the exit code is the command's own.
On GitHub the totals also go to the job's summary page.
"""

import glob
import os
import re
import subprocess
import sys

RESULT = re.compile(r"test result: \S+\. (\d+) passed; (\d+) failed; (\d+) ignored;")
SKIPPED = re.compile(r"SKIPPED ([\w:]+): (.+?)\s*$")
IGNORED = re.compile(r"test (\S+)(?: - .*)? \.\.\. ignored(?:, (.+?))?\s*$")


def totals(lines):
    """(passed, failed, [(name, why)]) of one or more test programs."""
    passed = failed = 0
    skipped = []
    here = {}  # this test program's own lines, each test once
    unnamed = []  # one thread for all tests: they have no name to go by
    for line in lines:
        m = SKIPPED.search(line)
        if m:
            if m[1] == "main":
                unnamed.append((m[1], m[2]))
            else:
                here.setdefault(m[1], m[2])
            continue
        m = IGNORED.search(line)
        if m:
            skipped.append((m[1], m[2] or "ignored"))
            continue
        m = RESULT.search(line)
        if m:
            said = list(here.items()) + unnamed
            passed += int(m[1]) - len(said)
            failed += int(m[2])
            skipped += said
            here, unnamed = {}, []
    return passed, failed, skipped


def report(passed, failed, skipped):
    out = [f"{passed} passed, {failed} failed, {len(skipped)} skipped"]
    out += [f"  skipped: {name} ({why})" for name, why in sorted(skipped)]
    return "\n".join(out)


def main(args):
    code = 0
    if args[:1] == ["--run"]:
        p = subprocess.Popen(args[1:], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        lines = []
        for raw in p.stdout:
            sys.stdout.buffer.write(raw)
            sys.stdout.buffer.flush()
            lines.append(raw.decode("utf-8", "replace"))
        code = p.wait()
    else:
        files = [f for a in args for f in (sorted(glob.glob(a)) or [a])]
        if not files:
            print(__doc__)
            return 2
        lines = []
        for f in files:
            with open(f, encoding="utf-8", errors="replace") as h:
                lines += h.readlines()
    text = report(*totals(lines))
    sys.stdout.buffer.write(("\n" + text + "\n").encode("utf-8"))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as h:
            h.write("### Tests\n\n```text\n" + text + "\n```\n")
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
