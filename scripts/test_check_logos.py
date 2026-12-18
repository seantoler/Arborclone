"""Unit tests for scripts/check-logos.py (no network, no gh).

    python -m unittest discover -s scripts -p "test_check_logos.py"
"""

import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("check_logos", HERE / "check-logos.py")
cl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cl)


def logo(service, data, url=None):
    return {"service": service, "rclone_type": service.lower(), "file": f"{service.lower()}.svg",
            "sha256": hashlib.sha256(data).hexdigest(), "source_url": url or f"https://example.test/{service}.svg",
            "guidelines_url": f"https://example.test/{service}/brand", "retrieved": "2026-12-17"}


class FakeGh:
    def __init__(self, open_issues=()):
        self.open = list(open_issues)
        self.calls = []

    def __call__(self, args, body=None):
        self.calls.append((args, body))
        if args[:2] == ["issue", "list"]:
            return json.dumps(self.open)
        return ""

    def actions(self):
        return [(a[1], a) for a, _ in self.calls if a[1] in ("create", "comment")]


class Check(unittest.TestCase):
    def setUp(self):
        self.manifest = [logo("Same", b"<svg>a</svg>"), logo("Changed", b"<svg>old</svg>"),
                         logo("Gone", b"<svg>x</svg>")]
        served = {"https://example.test/Same.svg": b"<svg>a</svg>",
                  "https://example.test/Changed.svg": b"<svg>new</svg>"}

        def fetch(url):
            if url not in served:
                raise OSError("HTTP Error 404: Not Found")
            return served[url]
        self.results = cl.check(self.manifest, fetch)

    def test_each_logo_is_same_changed_or_unreachable(self):
        self.assertEqual([r["state"] for r in self.results], ["same", "changed", "unreachable"])
        self.assertEqual(self.results[1]["source_sha256"], hashlib.sha256(b"<svg>new</svg>").hexdigest())
        self.assertIn("404", self.results[2]["error"])

    def test_one_issue_per_changed_or_unreachable_logo(self):
        g = FakeGh()
        done = cl.report_issues(self.results, "https://run", gh=g)
        self.assertEqual(done, [("create", "Logo check: the Changed logo changed at its source"),
                                ("create", "Logo check: the Gone logo's source could not be reached")])
        body = [b for a, b in g.calls if a[1] == "create"][0]
        self.assertIn("https://example.test/Changed/brand", body)
        self.assertIn("Nothing was replaced", body)
        self.assertIn("https://run", body)

    def test_an_open_issue_gets_a_comment_not_a_second_issue(self):
        g = FakeGh([{"number": 41, "title": "Logo check: the Changed logo changed at its source"},
                    {"number": 7, "title": "Logo check: the Changed logo changed at its source (old)"}])
        done = cl.report_issues(self.results, gh=g)
        self.assertEqual(done[0], ("comment", "Logo check: the Changed logo changed at its source"))
        comment = [a for a, _ in g.calls if a[1] == "comment"][0]
        self.assertEqual(comment[2], "41")

    def test_nothing_to_report_opens_nothing(self):
        g = FakeGh()
        self.assertEqual(cl.report_issues([self.results[0]], gh=g), [])
        self.assertEqual(g.calls, [])

    def test_new_files_are_kept_outside_the_logos_and_nothing_is_replaced(self):
        before = {p.name: p.read_bytes() for p in cl.MANIFEST.parent.iterdir()}
        with tempfile.TemporaryDirectory() as d:
            cl.save_changed(self.results, Path(d))
            self.assertEqual((Path(d) / "new-changed.svg").read_bytes(), b"<svg>new</svg>")
            summary = json.loads((Path(d) / "logo-check.json").read_text(encoding="utf-8"))
            self.assertEqual([s["state"] for s in summary], ["same", "changed", "unreachable"])
        self.assertEqual({p.name: p.read_bytes() for p in cl.MANIFEST.parent.iterdir()}, before)

    def test_the_logos_folder_is_refused_as_out_before_anything_is_fetched(self):
        fetched = []
        self.assertEqual(cl.main(["--out", str(cl.MANIFEST.parent / "x")], fetch=fetched.append), 2)
        self.assertEqual(fetched, [])
        self.assertFalse((cl.MANIFEST.parent / "x").exists())

    def test_the_manifest_is_well_formed(self):
        m = json.loads(cl.MANIFEST.read_text(encoding="utf-8"))
        self.assertEqual(len(m), 11)
        for e in m:
            for k in ("service", "rclone_type", "file", "sha256", "source_url", "guidelines_url", "retrieved"):
                self.assertTrue(e.get(k), f"{e.get('service')}: {k}")


if __name__ == "__main__":
    unittest.main()
