import hashlib
import json
from pathlib import Path
import tarfile
import tempfile
import subprocess
from unittest.mock import patch
import unittest

import distribute


class DistributionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        (root / "Cargo.toml").write_bytes((distribute.ROOT / "Cargo.toml").read_bytes())
        fixture_catalog = root / "crates/myr-language/src/catalog.rs"
        fixture_catalog.parent.mkdir(parents=True)
        fixture_catalog.write_text("pub const VERSION: u32 = 7;\n")
        for name in distribute.PLUGIN_FILES:
            destination = root / "editors/neovim" / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((distribute.ROOT / "editors/neovim" / name).read_bytes())
        subprocess.run(["git", "init", "-q", str(root)], check=True)
        subprocess.run(["git", "-C", str(root), "add", "."], check=True)
        subprocess.run(["git", "-C", str(root), "-c", "user.name=Synthetic test",
                        "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false",
                        "-c", "core.hooksPath=/dev/null", "commit", "-qm", "Runtime fixture"], check=True)
        patcher = patch.object(distribute, "ROOT", root)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_plugin_contains_only_runtime_with_verified_provenance(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp) / "myr.nvim"
            distribute.export_plugin(root, "HEAD")
            paths = {str(p.relative_to(root)) for p in root.rglob("*") if p.is_file()}
            self.assertEqual(paths, set(distribute.PLUGIN_FILES) | {"SOURCE.json"})
            source = json.loads((root / "SOURCE.json").read_text())
            self.assertEqual(source["revision"], distribute.commit("HEAD"))
            self.assertEqual(source["catalogVersion"], 7)
            for name, digest in source["sha256"].items():
                self.assertEqual(hashlib.sha256((root / name).read_bytes()).hexdigest(), digest)
            with self.assertRaises(FileExistsError):
                distribute.export_plugin(root, "HEAD")

    def test_tool_export_requires_matching_revision_and_records_binary_hashes(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            revision = distribute.commit("HEAD")
            version = distribute.identity(revision)["version"]
            binaries = []
            for name in ["myr-lsp", "myr-config"]:
                binary = root / name
                binary.write_text(f"#!/bin/sh\nprintf '%s\\n' '{name} {version} ({revision}; catalog 7)'\n")
                binary.chmod(0o755)
                binaries.append(binary)
            destination = root / "tools"
            distribute.export_tools(destination, revision, *binaries, "synthetic-target")
            metadata = json.loads((destination / "SOURCE.json").read_text())
            self.assertEqual(metadata["target"], "synthetic-target")
            for name,digest in metadata["sha256"].items():
                self.assertEqual(hashlib.sha256((destination / name).read_bytes()).hexdigest(),digest)
            binaries[0].write_text("#!/bin/sh\necho mismatched\n")
            with self.assertRaises(ValueError):
                distribute.export_tools(root / "bad", revision, *binaries, "synthetic-target")
            self.assertFalse((root / "bad").exists())

    def test_archive_is_reproducible_and_has_no_build_inputs(self):
        with tempfile.TemporaryDirectory() as temp:
            outputs = []
            for name in ["first", "second"]:
                root = Path(temp) / name / "myr.nvim"
                distribute.export_plugin(root, "HEAD")
                archive = distribute.archive(root)
                outputs.append(archive.read_bytes())
                with tarfile.open(archive) as tar:
                    self.assertEqual(len(tar.getmembers()), len(distribute.PLUGIN_FILES) + 1)
                    self.assertTrue(all(m.mtime == 0 and m.uid == 0 for m in tar))
            self.assertEqual(*outputs)


if __name__ == "__main__":
    unittest.main()
