"""Compare synthetic rustdoc messages without invoking Cargo."""

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

import missing_docs


def warning(name, line=1, source="src/lib.rs", code="missing_docs"):
    span = {
        "is_primary": True, "file_name": source, "line_start": line,
        "text": [{"text": f"pub fn {name}() {{}}"}],
    }
    return {
        "reason": "compiler-message", "target": {"name": "example"},
        "message": {
            "code": {"code": code}, "message": "missing documentation for a function",
            "spans": [span],
        },
    }


def log(*messages, success=True):
    finish = {"reason": "build-finished", "success": success}
    return StringIO("\n".join(map(json.dumps, [*messages, finish])))


class Inventory(unittest.TestCase):
    def compare(self, before, after):
        with patch("sys.argv", ["missing_docs.py", "before", "after"]), \
                patch.object(Path, "open", side_effect=[before, after]), \
                redirect_stdout(StringIO()) as output:
            return missing_docs.main(), output.getvalue()

    def test_ignore_line_drift_checkout_prefix_and_other_lints(self):
        moved = warning("keep", 42, "crates/example/src/lib.rs")
        result, _ = self.compare(log(warning("keep")), log(moved, warning("skip", code="unused")))
        self.assertEqual(result, 0)

    def test_removals_do_not_offset_new_or_repeated_items(self):
        before = log(warning("old"), warning("kept"), warning("gone"))
        after = log(warning("kept"), warning("new"), warning("kept"))
        result, output = self.compare(before, after)
        self.assertEqual(result, 1)
        self.assertIn("+1 example/lib.rs: missing documentation for a function: pub fn kept()", output)
        self.assertIn("3 baseline, 3 candidate, 2 new", output)

    def test_reject_failed_or_truncated_logs(self):
        for invalid in (log(success=False), StringIO(""), StringIO("{")):
            with self.assertRaises(SystemExit) as error, redirect_stderr(StringIO()):
                self.compare(log(warning("old")), invalid)
            self.assertEqual(error.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
