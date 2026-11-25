import contextlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from test_support.runner import ROOT, cases, run_suite, select_cases
from test_support.timing import Measurement


def load_suite(relative):
    spec = importlib.util.spec_from_file_location(Path(relative).stem, ROOT / relative)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class SelectionTests(unittest.TestCase):
    def test_registered_matrices_preserve_all_existing_cases(self):
        for path, workflows, count in [
            ("crates/myr/tests/playground_pty.py", 24, 53),
            ("crates/myr/tests/background_pty.py", 2, 4),
        ]:
            with self.subTest(path=path):
                suite = load_suite(path)
                available = suite.registered_cases()
                self.assertEqual(len(select_cases(available)), count)
                self.assertEqual(len({case.workflow for case in available}), workflows)
                for case in available:
                    self.assertEqual(select_cases(available, [case.workflow], [case.width], [case.color]), [case])

    def test_bad_or_empty_selections_fail_before_build_or_callback(self):
        available = cases("one", lambda *args: self.fail("Unexpected workflow"), ((120, False),))
        for selectors in [["--workflow", "typo"], ["--width", "80"], ["--color", "plain"]]:
            with self.subTest(selectors=selectors), contextlib.redirect_stderr(io.StringIO()), patch("test_support.runner.run_command") as build:
                with self.assertRaises(SystemExit) as exit:
                    run_suite("test", available, "missing", ["cargo", "build"], ["--build", *selectors])
                self.assertEqual(exit.exception.code, 2)
                build.assert_not_called()
        for values in [[], available * 2]:
            with self.assertRaises(ValueError):
                select_cases(values)
        available += cases("two", lambda *args: None, ((80, True),))
        with self.assertRaises(ValueError):
            select_cases(available, ["one", "two"], [120])

    def test_list_does_not_build_and_selected_workflow_runs_once(self):
        seen = []
        available = cases("one", lambda b, a, w, p: seen.append((w, p)))
        with contextlib.redirect_stdout(io.StringIO()), patch("test_support.runner.run_command") as build:
            run_suite("test", available, "missing", ["cargo"], ["--build", "--list"])
            build.assert_not_called()
        self.assertEqual(seen, [])
        with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(io.StringIO()):
            report = Path(temp) / "timing.json"
            run_suite("test", available, "missing", [], [sys.executable, "--workflow", "one", "--width", "120", "--timings", str(report)])
            data = json.loads(report.read_text())
        self.assertEqual(seen, [(120, False)])
        self.assertEqual(data["selected"], ["one/120/color"])
        self.assertEqual(data["cases"][0]["status"], "PASS")

    def test_failure_is_reported_and_stops_remaining_cases(self):
        def fail(*args):
            raise AssertionError("Synthetic failure")
        with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(io.StringIO()):
            report = Path(temp) / "timing.json"
            with self.assertRaisesRegex(AssertionError, "Synthetic failure"):
                run_suite("test", cases("bad", fail), "missing", [], [sys.executable, "--timings", str(report)])
            data = json.loads(report.read_text())
        self.assertEqual(len(data["cases"]), 1)
        self.assertEqual(data["cases"][0]["status"], "FAIL")

    def test_phase_measurements_separate_setup_sessions_and_checks(self):
        result = Measurement(started=10, sessions=[(15, 20), (18, 22), (25, 30)]).finish(33)
        self.assertEqual(result, dict(total=23, setup=5, terminal=12, checks=6, sessions=3))


if __name__ == "__main__":
    unittest.main()
