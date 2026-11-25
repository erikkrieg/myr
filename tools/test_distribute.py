import hashlib
import json
from pathlib import Path
import tarfile
import tempfile
import unittest

import distribute


class DistributionTests(unittest.TestCase):
    def test_plugin_contains_only_runtime_with_verified_provenance(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "myr.nvim"
            distribute.export_plugin(root, "HEAD")
            paths = {str(p.relative_to(root)) for p in root.rglob("*") if p.is_file()}
            self.assertEqual(paths, set(distribute.PLUGIN_FILES) | {"SOURCE.json"})
            source = json.loads((root / "SOURCE.json").read_text())
            self.assertEqual(source["revision"], distribute.commit("HEAD"))
            for name, digest in source["sha256"].items():
                self.assertEqual(hashlib.sha256((root / name).read_bytes()).hexdigest(), digest)
            with self.assertRaises(FileExistsError):
                distribute.export_plugin(root, "HEAD")

    def test_archive_is_reproducible_and_has_no_build_inputs(self):
        with tempfile.TemporaryDirectory() as temp:
            outputs = []
            for name in ["first", "second"]:
                root = Path(temp) / name / "myr.nvim"
                distribute.export_plugin(root, "HEAD")
                archive = distribute.archive(root)
                outputs.append(archive.read_bytes())
                with tarfile.open(archive) as tar:
                    self.assertEqual(len(tar.getmembers()), 6)
                    self.assertTrue(all(m.mtime == 0 and m.uid == 0 for m in tar))
            self.assertEqual(*outputs)


if __name__ == "__main__":
    unittest.main()
