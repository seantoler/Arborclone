"""python3 -m unittest discover -s scripts -p "test_test_totals.py" """

import importlib.util
import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("test_totals", os.path.join(HERE, "test-totals.py"))
tt = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tt)

ONE = """
running 4 tests
test opens_a_window ... ignored, needs ARBORCLONE_EXPLORER_WINDOW_TEST=1
test plain ... ok
SKIPPED no_cloud_files: the Cloud Files API is not available on this machine
SKIPPED no_cloud_files: the Cloud Files API is not available on this machine
test no_cloud_files ... ok
test wrong ... FAILED

test result: FAILED. 2 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.10s
""".splitlines()


class Totals(unittest.TestCase):
    def test_a_test_that_could_not_run_is_not_passed(self):
        p, f, s = tt.totals(ONE)
        self.assertEqual((p, f, len(s)), (1, 1, 2))
        self.assertIn("1 passed, 1 failed, 2 skipped", tt.report(p, f, s))
        self.assertIn("no_cloud_files (the Cloud Files API", tt.report(p, f, s))

    def test_programs_add_up_and_keep_their_own_names(self):
        p, f, s = tt.totals(ONE + ONE)
        self.assertEqual((p, f, len(s)), (2, 2, 4))

    def test_one_thread_for_all_tests_counts_each_line(self):
        t = ["SKIPPED main: a", "SKIPPED main: a", "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured"]
        self.assertEqual(tt.totals(t)[0], 1)

    def test_a_line_in_the_middle_of_captured_output(self):
        t = ["test x ... SKIPPED x: no desktop", "ok", "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured"]
        self.assertEqual(tt.totals(t)[0], 0)

    def test_the_commands_own_exit_code_comes_back(self):
        env = {k: v for k, v in os.environ.items() if k != "GITHUB_STEP_SUMMARY"}
        r = subprocess.run(
            [sys.executable, os.path.join(HERE, "test-totals.py"), "--run", sys.executable, "-c",
             "print('test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured'); raise SystemExit(101)"],
            capture_output=True, text=True, env=env)
        self.assertEqual(r.returncode, 101)
        self.assertIn("1 passed, 1 failed, 0 skipped", r.stdout)


if __name__ == "__main__":
    unittest.main()
