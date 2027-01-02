#!/usr/bin/env python3
"""Checks the website's files in website/ before they go online.

Every page is filled in, every link inside the site leads somewhere, nothing
is loaded from another company, and all download buttons lead to the same
installer. With --online it also asks GitHub whether that installer is public,
so the site can't go online with a button that leads nowhere.
"""
import re
import sys
import urllib.request
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "website"
DOWNLOAD = re.compile(
    r"https://github\.com/seantoler/Arborclone/releases/download/v([^/]+)/Arborclone-\1-windows-x64-setup\.exe"
)


def problems(site):
    pages = {p.name: p.read_text(encoding="utf-8") for p in site.glob("*.html")}
    ids = {n: set(re.findall(r'\bid="([^"]+)"', t)) for n, t in pages.items()}
    found, downloads = [], set()
    for name in ("index.html", "help.html", "privacy.html"):
        if name not in pages:
            found.append(f"{name} is missing")
    for name, text in pages.items():
        if "<mark>" in text:
            found.append(f"{name}: a place marked <mark> isn't filled in yet")
        for src in re.findall(r'\bsrc="([^"]+)"', text) + re.findall(r'<link rel="(?:icon|preload|stylesheet)" href="([^"]+)"', text):
            if not src.startswith("/") or src.startswith("//"):
                found.append(f"{name}: loads {src}, which isn't one of our own files")
            elif not (site / src[1:]).is_file():
                found.append(f"{name}: {src} doesn't exist")
        for href in re.findall(r'<a\b[^>]*\bhref="([^"]*)"', text):
            if "/releases/download/" in href:
                downloads.add(href)
                if not DOWNLOAD.fullmatch(href):
                    found.append(f"{name}: unexpected download address {href}")
            elif href.startswith(("/", "#")) or not href:
                path, _, part = href.partition("#")
                target = name if not path else (path[1:] or "index") + ".html"
                if target not in pages:
                    found.append(f"{name}: {href!r} leads nowhere")
                elif part and part not in ids[target]:
                    found.append(f"{name}: {href} names a part that doesn't exist")
    for css in site.glob("*.css"):
        for url in re.findall(r"url\(([^)]+)\)", css.read_text(encoding="utf-8")):
            if not (site / url.lstrip("/")).is_file():
                found.append(f"{css.name}: {url} doesn't exist")
    if len(downloads) != 1:
        found.append(f"the download buttons lead to {len(downloads)} addresses, not one: {sorted(downloads)}")
    return found, downloads


def main():
    found, downloads = problems(SITE)
    if "--online" in sys.argv and not found:
        url = downloads.pop()
        try:
            urllib.request.urlopen(urllib.request.Request(url, method="HEAD"), timeout=60)
        except OSError as e:
            found.append(f"the installer isn't public: {url} ({e})")
    for line in found:
        print(line)
    print("The website has problems." if found else "The website's files are fine.")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
