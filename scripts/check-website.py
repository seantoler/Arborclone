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
        loads = re.findall(r'\bsrc="([^"]+)"', text)
        for tag in re.findall(r"<link\b[^>]*>", text):
            if 'rel="canonical"' not in tag:
                loads += re.findall(r'\bhref="([^"]+)"', tag)
        for srcset in re.findall(r'\bsrcset="([^"]+)"', text):
            loads += [part.split()[0] for part in srcset.split(",")]
        # url(#name) points into the page's own drawing
        loads += [u for u in re.findall(r"url\(([^)]+)\)", text) if not u.startswith("#")]
        for src in loads:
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
            elif not href.startswith(("https://", "mailto:")):
                found.append(f"{name}: {href!r} must start with /, # or https://")
    for js in site.glob("*.js"):
        if "//" in re.sub(r"^\s*//.*$", "", js.read_text(encoding="utf-8"), flags=re.M):
            found.append(f"{js.name}: names an address, and the site's scripts load nothing")
    for css in site.glob("*.css"):
        style = css.read_text(encoding="utf-8")
        if "@import" in style:
            found.append(f"{css.name}: @import isn't checked here, so don't use it")
        for url in re.findall(r"url\(([^)]+)\)", style):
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
