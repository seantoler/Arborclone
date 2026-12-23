#!/usr/bin/env python3
"""The list of every open-source library in Arborclone, with its license.

    python scripts/third-party-licenses.py            check, then write the installer's text file
    python scripts/third-party-licenses.py --check    check only (CI)
    python scripts/third-party-licenses.py --update   make the list again

The list is `crates/arborclone-app/ui/licenses/open-source.json`: Settings >
About > Licenses and credits > All other open-source libraries shows it, and
the installer's THIRD-PARTY-LICENSES.txt is written from it. It is made from
what the two programs really contain (D-094):

- Arborclone.exe: `cargo tree` for `arborclone-app` on Windows, normal
  dependencies only: nothing that only runs while building, testing, or on
  another system. The license files come from each crate as published.
- rclone.exe: the module list Go writes into the program itself. The license
  files come from proxy.golang.org, for exactly the versions named there.
- EXTRA below: what is built in and is in neither list.

The check makes the list again and compares. It needs no network for rclone:
a published module version never changes, so the texts taken once stay right
for as long as the program names the same versions. It fails if a library is
missing, left over or has another version, license or text, and if a library
has no license text or one this script cannot name.
"""

import argparse
import concurrent.futures
import io
import json
import os
import re
import subprocess
import sys
import urllib.request
import zipfile

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = "x86_64-pc-windows-msvc"
LIST = os.path.join(REPO, "crates", "arborclone-app", "ui", "licenses", "open-source.json")
RCLONE = os.path.join(REPO, "vendor", "rclone", "windows-amd64", "rclone.exe")
TEXT_FILE = os.path.join(REPO, "target", "licenses", "THIRD-PARTY-LICENSES.txt")

LICENSE_FILE = re.compile(r"(?i)^(licen[sc]e|copying|notice|unlicense|copyright|patents)(?!.*\.(go|rs|py|yml|html)$)")
# Folders whose code is not in the programs: other languages and systems,
# separate commands, examples.
NOT_BUILT = {"cmd", "webfiles", "dart", "swift", "examples", "testdata", ".github", "sqlcipher", "xdg_desktop_portal"}

# Crates published without their license text: it is taken from their
# repository (licenses/extra).
NO_FILE = {
    "alloc-stdlib": "alloc-stdlib.txt",
    "webview2-com": "webview2-com.txt",
    "webview2-com-sys": "webview2-com.txt",
}


# What the list calls the two programs.
PROGRAM = {"app": "Arborclone.exe", "rclone": "rclone.exe"}


def fail(why):
    sys.exit(f"third-party-licenses.py: {why}")


def read(*path):
    with open(os.path.join(REPO, *path), encoding="utf-8", errors="replace") as fh:
        return fh.read()


def clean(text):
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip().split("\n"))


def spdx(text):
    return re.sub(r"\s*/\s*", " OR ", text)


def built(path):
    return not NOT_BUILT.intersection(re.split(r"[\\/]", path)[:-1])


def crates():
    """The crates compiled into Arborclone.exe, and where each one lies."""

    def cargo(*a):
        return subprocess.run(["cargo", *a], cwd=REPO, check=True, stdout=subprocess.PIPE).stdout.decode("utf-8")

    tree = cargo(
        "tree", "--locked", "-p", "arborclone-app", "-e", "normal,no-proc-macro",
        "--target", TARGET, "--prefix", "none", "-f", "{p}",
    )  # fmt: skip
    names = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    meta = json.loads(cargo("metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET))
    packages = {(p["name"], "v" + p["version"]): p for p in meta["packages"]}
    out = []
    for key in names:
        p = packages.get(key) or fail(f"cargo metadata does not know {key}")
        if p["source"]:  # not one of our own
            out.append(p)
    return out


def crate_library(p):
    folder = os.path.dirname(p["manifest_path"])
    texts = []
    for d, dirs, files in os.walk(folder):
        dirs.sort()
        for f in sorted(files):
            path = os.path.relpath(os.path.join(d, f), folder)
            listed = LICENSE_FILE.match(f) or os.path.dirname(path) == "LICENSES"
            if listed and built(path):
                texts.append(clean(read(d, f)))
    if not texts and p["name"] in NO_FILE:
        texts = [clean(read("licenses", "extra", NO_FILE[p["name"]]))]
    return entry("app", p["name"], p["version"], spdx(p.get("license") or ""), p.get("repository"), texts)


def modules():
    """The modules Go recorded in rclone.exe, and Go's own version."""
    if not os.path.exists(RCLONE):
        fail("rclone.exe is not there: run scripts/fetch-rclone")
    with open(RCLONE, "rb") as fh:
        b = fh.read()
    start = b.find(b"path\tgithub.com/rclone/rclone\nmod\t")
    end = b.find(b"\nbuild\t", start)
    go = re.search(rb"\xff Go buildinf:.{0,64}?go(1\.\d+(?:\.\d+)?)", b, re.S)
    if start < 0 or end < 0 or not go:
        fail("rclone.exe holds no list of its modules")
    out = []
    for line in b[start:end].decode("utf-8").split("\n"):
        part = line.split("\t")
        if part[0] == "dep":
            out.append((part[1], part[2]))
        elif part[0] == "=>":  # replaced by another module
            out[-1] = (part[1], part[2])
    if len(out) < 100:
        fail(f"only {len(out)} modules found in rclone.exe")
    return out, go.group(1).decode()


class Remote(io.RawIOBase):
    """A file on a web server, read in parts: some modules are very large,
    and only their license files are wanted."""

    def __init__(self, url):
        with urllib.request.urlopen(urllib.request.Request(url, method="HEAD"), timeout=60) as r:
            self.url, self.size, self.at = r.geturl(), int(r.headers["Content-Length"]), 0

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, to, whence=0):
        self.at = to + (0, self.at, self.size)[whence]
        return self.at

    def readinto(self, buf):
        n = min(len(buf), self.size - self.at)
        if n <= 0:
            return 0
        part = {"Range": f"bytes={self.at}-{self.at + n - 1}"}
        with urllib.request.urlopen(urllib.request.Request(self.url, headers=part), timeout=60) as r:
            if r.status != 206:
                raise OSError(f"{self.url}: no part given ({r.status})")
            data = r.read()
        buf[: len(data)] = data
        self.at += len(data)
        return len(data)


def named(text):
    """The license a text is, or None."""
    t = re.sub(r"[\s*#>]+", " ", text).lower()
    found = [
        name
        for name, words in (
            ("Apache-2.0", ("apache license", "version 2.0")),
            ("MPL-2.0", ("mozilla public license", "2.0")),
            ("CC0-1.0", ("cc0 1.0 universal",)),
            ("Unlicense", ("this is free and unencumbered software released into the public domain",)),
            ("ISC", ("permission to use, copy, modify, and/or distribute this software for any purpose with or without fee",)),
            ("ISC", ("permission to use, copy, modify, and distribute this software for any purpose with or without fee",)),
            ("MIT", ("permission is hereby granted, free of charge", "the software is provided")),
            ("GPL", ("gnu general public license", "everyone is permitted to copy")),
            ("LGPL-3.0", ("gnu lesser general public license", "version 3", "everyone is permitted to copy")),
            ("AGPL", ("gnu affero general public license", "everyone is permitted to copy")),
        )
        if all(w in t for w in words)
    ]
    if "redistribution and use in source and binary forms" in t:
        third = re.search(r"(neither the names? of|names? of .{0,120}?may (not )?be used to endorse|may not be used to endorse)", t)
        found.append("BSD-3-Clause" if third else "BSD-2-Clause")
    if "LGPL-3.0" in found:  # its text names the GPL
        found.remove("GPL")
    return " AND ".join(dict.fromkeys(found)) or None


def module_library(module):
    name, version = module
    proxy = re.sub("[A-Z]", lambda m: "!" + m[0].lower(), f"{name}/@v/{version}")
    z = zipfile.ZipFile(io.BufferedReader(Remote(f"https://proxy.golang.org/{proxy}.zip"), 1 << 18))
    root = f"{name}@{version}/"
    files = [f[len(root) :] for f in z.namelist()]
    files = sorted((f for f in files if LICENSE_FILE.match(f.split("/")[-1]) and built(f)), key=lambda f: (f.count("/"), f))
    texts = [clean(z.read(root + f).decode("utf-8", "replace")) for f in files]
    top = [named(t) for f, t in zip(files, texts) if "/" not in f and not re.match("(?i)notice|patents|copying_notes", f)]
    top = list(dict.fromkeys(x for x in top if x))
    if "LGPL-3.0" in top:  # written as additions to the GPL, which has to go with it
        texts.append(clean(read("licenses", "extra", "GPL-3.0.txt")))
    if any(re.match("A?GPL", x) for x in top):
        fail(f"{name} {version} is under the {' and '.join(top)}: ask before it is shipped")
    # Files named for one license each are a choice between them.
    choice = {"LICENSE-APACHE", "LICENSE-MIT"} <= {f.split(".")[0].upper() for f in files}
    lic = (" OR " if choice else " AND ").join(top)
    return entry("rclone", name, version, lic, f"https://pkg.go.dev/{name}@{version}", texts)


def extra(rust, go):
    """Built in, and in neither program's own list."""

    def crate(name):
        return next(os.path.dirname(p["manifest_path"]) for p in rust if p["name"] == name)

    sqlite = read(crate("libsqlite3-sys"), "sqlite3", "sqlite3.h")
    with open(os.path.join(crate("webview2-com-sys"), "x64", "WebView2Loader.dll"), "rb") as fh:
        dll = fh.read().decode("utf-16-le", "ignore")
    text = lambda f: clean(read("licenses", "extra", f))  # noqa: E731
    apache = clean(read("licenses", "Tauri-LICENSE-APACHE-2.0.txt"))
    return [
        # Whichever stable Rust builds the release: the license is the same.
        entry("app", "Rust standard library", "1 (stable)", "MIT OR Apache-2.0", "https://www.rust-lang.org", [text("Rust-MIT.txt"), apache]),
        entry(
            "app", "SQLite", re.search(r'#define SQLITE_VERSION\s+"([\d.]+)"', sqlite)[1], "Public domain", "https://sqlite.org",
            [clean("\n".join(re.sub(r"^\*\* ?", "", x) for x in sqlite.split("****")[0].split("\n")[2:] if x != "*"))],
        ),
        entry(
            "app", "WebView2 loader", re.search(r"FileVersion\0+([\d.]+)", dll)[1], "BSD-3-Clause",
            "https://aka.ms/webview2", [text("WebView2-SDK.txt")],
        ),
        # The installer and the uninstaller, as the Tauri CLI that
        # .github/workflows/release.yml pins makes them.
        entry("app", "NSIS", "3.13", "Zlib AND bzip2-1.0.6 AND CPL-1.0", "https://nsis.sourceforge.io", [text("NSIS.txt")]),
        entry("app", "nsis_tauri_utils", "0.6.1", "MIT OR Apache-2.0", "https://github.com/tauri-apps/nsis-tauri-utils", [text("nsis_tauri_utils.txt"), apache]),
        entry("rclone", "Go standard library", go, "BSD-3-Clause", "https://go.dev", [text("Go.txt")]),
    ]  # fmt: skip


def entry(program, name, version, lic, url, texts):
    texts = list(dict.fromkeys(t for t in texts if t))
    if not lic or not texts:
        fail(f"{name} {version}: {'no license this script can name' if texts else 'no license text'}")
    return {"program": program, "name": name, "version": version, "license": lic, "url": url or "", "texts": texts}


def load():
    try:
        with open(LIST, encoding="utf-8") as fh:
            d = json.load(fh)
    except FileNotFoundError:
        return []
    return [{**x, "texts": [d["texts"][i] for i in x["texts"]]} for x in d["libraries"]]


def dump(libraries):
    """One library a line, each different text once."""
    texts = {}
    rows = []
    for x in libraries:
        rows.append({**x, "texts": [texts.setdefault(t, len(texts)) for t in x["texts"]]})
    line = lambda v: json.dumps(v, ensure_ascii=False)  # noqa: E731
    return '{"libraries": [\n%s\n],\n"texts": [\n%s\n]}\n' % (",\n".join(map(line, rows)), ",\n".join(map(line, texts)))


def differences(old, new):
    key = lambda x: (x["program"], x["name"], x["version"])  # noqa: E731
    a, b = {key(x): x for x in old}, {key(x): x for x in new}
    yield from (f"not in the list: {n} {v} (in {p})" for p, n, v in sorted(b.keys() - a.keys()))
    yield from (f"no longer built in: {n} {v} (in {p})" for p, n, v in sorted(a.keys() - b.keys()))
    yield from (f"license or text changed: {k[1]} {k[2]} (in {k[0]})" for k in sorted(a.keys() & b.keys()) if a[k] != b[k])


def text_file(libraries):
    out = [
        "Open-source software in Arborclone",
        "==================================",
        "",
        "Arborclone itself is licensed under MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE).",
        "rclone's own notice is in rclone-COPYING.txt.",
        f"Below: the {len(libraries)} libraries built into Arborclone.exe and rclone.exe.",
        "",
    ]
    for x in libraries:
        out += ["=" * 78, f'{x["name"]} {x["version"]} (in {PROGRAM[x["program"]]})', f'License: {x["license"]}', x["url"], "=" * 78, ""]
        out += ["\n\n---\n\n".join(x["texts"]), ""]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--update", action="store_true")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    old = load()
    rust = crates()
    mods, go = modules()
    have = {(x["name"], x["version"]): x for x in old if x["program"] == "rclone"}
    missing = [m for m in mods if m not in have]
    if args.update:
        with concurrent.futures.ThreadPoolExecutor(12) as pool:
            have.update(zip(mods, pool.map(module_library, mods)))
    elif missing:
        have.update((m, entry("rclone", *m, "?", "", ["?"])) for m in missing)
    new = [crate_library(p) for p in rust] + extra(rust, go) + [have[m] for m in mods]
    new.sort(key=lambda x: (x["program"] != "app", x["name"].lower(), x["version"]))

    said = list(differences(old, new))
    if args.update:
        with open(LIST, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(dump(new))
        print("\n".join(said) or "nothing changed")
    elif said:
        print("\n".join(said))
        fail("the list of open-source libraries is out of date: run python scripts/third-party-licenses.py --update")
    if not args.check:
        os.makedirs(os.path.dirname(TEXT_FILE), exist_ok=True)
        with open(TEXT_FILE, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text_file(new))
    print(f"{len(new)} open-source libraries, each with its license")


if __name__ == "__main__":
    main()
