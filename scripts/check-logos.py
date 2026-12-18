#!/usr/bin/env python3
"""Weekly check of the bundled cloud service logos (D-087).

Fetches each logo in crates/arborclone-app/ui/logos/manifest.json from its
source and compares it with the bundled file's SHA-256. It never replaces a
bundled file: a person reads the brand's guidelines first. With --issues it
opens one GitHub issue per changed logo (or comments on the one already
open), and one per source that could not be reached.

    python scripts/check-logos.py                    # report only
    python scripts/check-logos.py --issues --out DIR # what the workflow runs
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "crates" / "arborclone-app" / "ui" / "logos" / "manifest.json"
# A plain client name: no names, addresses or accounts in requests.
USER_AGENT = "Mozilla/5.0 (compatible; logo-check)"


def fetch(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check(manifest: list[dict], fetch=fetch) -> list[dict]:
    """One result per logo: state same, changed or unreachable."""
    out = []
    for logo in manifest:
        r = {"service": logo["service"], "file": logo["file"], "source_url": logo["source_url"],
             "guidelines_url": logo["guidelines_url"], "bundled_sha256": logo["sha256"]}
        try:
            data = fetch(logo["source_url"])
        except Exception as e:  # any failure to fetch is reported, not fatal
            r.update(state="unreachable", error=f"{type(e).__name__}: {e}"[:300])
        else:
            h = sha256(data)
            r.update(state="same" if h == logo["sha256"] else "changed", source_sha256=h,
                     source_size=len(data), data=data)
        out.append(r)
    return out


def issue_title(r: dict) -> str:
    if r["state"] == "changed":
        return f"Logo check: the {r['service']} logo changed at its source"
    return f"Logo check: the {r['service']} logo's source could not be reached"


def issue_body(r: dict, run_url: str | None) -> str:
    lines = [f"Service: **{r['service']}** (`crates/arborclone-app/ui/logos/{r['file']}`)",
             f"Source: {r['source_url']}",
             f"Brand guidelines: {r['guidelines_url']}",
             f"Bundled SHA-256: `{r['bundled_sha256']}`"]
    if r["state"] == "changed":
        lines += [f"Source SHA-256 now: `{r['source_sha256']}` ({r['source_size']} bytes)", "",
                  "Nothing was replaced. Before updating the bundled file: read the brand's guidelines, "
                  "look at the new file (it is in the run's artifact), then replace the file and update "
                  "`sha256` and `retrieved` in `ui/logos/manifest.json` (tests/panel_assets.rs checks them)."]
    else:
        lines += [f"Error: `{r['error']}`", "",
                  "The bundled file is unchanged. If the source moved, find the brand's current file "
                  "and update `source_url` in `ui/logos/manifest.json`."]
    if run_url:
        lines += ["", f"Run: {run_url}"]
    return "\n".join(lines) + "\n"


def gh(args: list[str], body: str | None = None) -> str:
    return subprocess.run(["gh", *args], input=body, text=True, capture_output=True, check=True).stdout


def report_issues(results: list[dict], run_url: str | None = None, gh=gh) -> list[tuple[str, str]]:
    """Open or comment on one issue per changed or unreachable logo.
    Returns what was done, as (action, title) pairs."""
    done = []
    for r in results:
        if r["state"] == "same":
            continue
        title = issue_title(r)
        body = issue_body(r, run_url)
        found = json.loads(gh(["issue", "list", "--state", "open", "--search", f'"{title}" in:title',
                               "--json", "number,title"]) or "[]")
        number = next((i["number"] for i in found if i["title"] == title), None)
        if number is not None:
            gh(["issue", "comment", str(number), "--body-file", "-"], body)
            done.append(("comment", title))
        else:
            gh(["issue", "create", "--title", title, "--body-file", "-"], body)
            done.append(("create", title))
    return done


def save_changed(results: list[dict], out: Path) -> None:
    """Keep the new files for a person to look at, outside the repository's logos."""
    out.mkdir(parents=True, exist_ok=True)
    for r in results:
        if r["state"] == "changed":
            (out / f"new-{r['file']}").write_bytes(r["data"])
    summary = [{k: v for k, v in r.items() if k != "data"} for r in results]
    (out / "logo-check.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")


def main(argv=None, fetch=fetch) -> int:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--issues", action="store_true", help="open or comment on GitHub issues (uses gh)")
    p.add_argument("--out", type=Path, help="folder for the new files and a JSON summary")
    p.add_argument("--run-url", help="link to the workflow run, for the issues")
    a = p.parse_args(argv)
    if a.out and a.out.resolve().is_relative_to(MANIFEST.parent.resolve()):
        print("--out must not be the logos folder: nothing is replaced automatically", file=sys.stderr)
        return 2
    manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    results = check(manifest, fetch)
    for r in results:
        extra = r.get("error") or r.get("source_sha256", "")
        print(f"{r['state']:<12} {r['service']:<14} {extra}")
    if a.out:
        save_changed(results, a.out)
    if a.issues:
        for action, title in report_issues(results, a.run_url):
            print(f"{action}: {title}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
