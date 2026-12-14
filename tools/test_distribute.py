import base64
from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import tarfile
import tempfile
import subprocess
from unittest.mock import patch
import unittest

import distribute


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args]).decode().strip()


def snapshot(root):
    git(root, "add", "-A")
    git(root, "commit", "-qm", "Synthetic snapshot")
    return git(root, "rev-parse", "HEAD")


class DistributionFixture(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.scratch = Path(temporary.name)
        self.enterContext(patch.dict(os.environ, {
            "PATH": os.environ["PATH"], "HOME": str(self.scratch),
            "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_ALLOW_PROTOCOL": "", "GIT_TERMINAL_PROMPT": "0",
            "GIT_AUTHOR_NAME": "Synthetic test", "GIT_AUTHOR_EMAIL": "test@example.invalid",
            "GIT_COMMITTER_NAME": "Synthetic test", "GIT_COMMITTER_EMAIL": "test@example.invalid",
            "GIT_AUTHOR_DATE": "2025-01-01T00:00:00Z", "GIT_COMMITTER_DATE": "2025-01-01T00:00:00Z",
        }, clear=True))
        root = self.scratch / "source"
        root.mkdir()
        (root / "Cargo.toml").write_bytes((distribute.ROOT / "Cargo.toml").read_bytes())
        fixture_catalog = root / "crates/myr-language/src/catalog.rs"
        fixture_catalog.parent.mkdir(parents=True)
        fixture_catalog.write_text("pub const VERSION: u32 = 7;\n")
        files = [distribute.plugin_source(name) for name in distribute.PLUGIN_FILES]
        files += ["crates/myr-layout/licenses/Catppuccin.txt", "crates/myr-layout/licenses/Dracula.txt"]
        for name in files:
            destination = root / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((distribute.ROOT / name).read_bytes())
        git(root, "init", "-q", "--template=", "-b", "main")
        self.source = snapshot(root)
        self.enterContext(patch.object(distribute, "ROOT", root))


class DistributionTests(DistributionFixture):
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
            shell = shutil.which("sh")
            self.assertIsNotNone(shell, "The synthetic tool binaries require sh on PATH")
            binaries = []
            for name in ["myr-lsp", "myr-config"]:
                binary = root / name
                binary.write_text(f"#!{shell}\nprintf '%s\\n' '{name} {version} ({revision}; catalog 7)'\n")
                binary.chmod(0o755)
                binaries.append(binary)
            destination = root / "tools"
            notice = "THIRD-PARTY/inventory.json"
            with patch.object(distribute, "dependency_notices", return_value={notice: b"{}"}) as collect:
                distribute.export_tools(destination, revision, *binaries, "synthetic-target")
                collect.assert_called_once_with(revision, "synthetic-target")
            with patch.object(distribute, "dependency_notices", side_effect=ValueError("missing terms")):
                with self.assertRaisesRegex(ValueError, "missing terms"):
                    distribute.export_tools(root / "missing", revision, *binaries, "synthetic-target")
                self.assertFalse((root / "missing").exists())
            metadata = json.loads((destination / "SOURCE.json").read_text())
            self.assertEqual(metadata["target"], "synthetic-target")
            self.assertEqual(set(metadata["sha256"]), {
                "bin/myr-lsp", "bin/myr-config", "LICENSE-MIT", "LICENSE-APACHE",
                "licenses/Catppuccin.txt", "licenses/Dracula.txt", notice,
            })
            for name,digest in metadata["sha256"].items():
                self.assertEqual(hashlib.sha256((destination / name).read_bytes()).hexdigest(),digest)
            binaries[0].write_text(f"#!{shell}\necho mismatched\n")
            with self.assertRaises(ValueError):
                distribute.export_tools(root / "bad", revision, *binaries, "synthetic-target")
            self.assertFalse((root / "bad").exists())

    def test_export_refuses_embedded_checkout_and_cargo_home_before_execution(self):
        tool = self.scratch / "synthetic"
        for origin in (distribute.ROOT, self.scratch / "registry"):
            with self.subTest(origin=origin), patch.dict(os.environ, {"CARGO_HOME": str(self.scratch / "registry")}):
                tool.write_bytes(b"test " + os.fsencode(origin / "file.rs"))
                with self.assertRaisesRegex(ValueError, "remap-path-prefix"):
                    distribute.export_tools(self.scratch / "leaked", "HEAD", tool, tool, "synthetic-target")
                self.assertFalse((self.scratch / "leaked").exists())

    def test_notices_require_an_unmodified_revision(self):
        (distribute.ROOT / "Cargo.lock").write_text("synthetic")
        with self.assertRaisesRegex(ValueError, "clean checkout"):
            distribute.dependency_notices(self.source, "synthetic-target")
        snapshot(distribute.ROOT)
        with self.assertRaisesRegex(ValueError, "clean checkout"):
            distribute.dependency_notices(self.source, "synthetic-target")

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


class MirrorTests(DistributionFixture):
    def setUp(self):
        super().setUp()
        self.mirror = self.scratch / "mirror"
        distribute.export_plugin(self.mirror, self.source)
        git(self.mirror, "init", "-q", "--template=", "-b", "main")
        self.base = snapshot(self.mirror)
        (distribute.ROOT / "editors/neovim/README.md").write_text("Reviewed change\n")
        self.revision = snapshot(distribute.ROOT)
        self.requests = []
        self.replies = []
        local = subprocess.check_output

        def offline(command, **kwargs):
            if command[0] == "git":
                return local(command, **kwargs)
            self.assertEqual(command, [
                "gh", "api", "--hostname", "github.com", "--method", "POST", "graphql", "--input", "-",
            ])
            self.requests.append(json.loads(kwargs["input"]))
            self.assertTrue(self.replies, "Unexpected GitHub request")
            return json.dumps(self.replies.pop(0)()).encode()

        self.enterContext(patch.object(subprocess, "check_output", side_effect=offline))

    def run_mirror(self, approval=None, revision="HEAD"):
        with redirect_stdout(io.StringIO()) as output:
            distribute.publish_plugin(distribute.MIRROR, revision, self.mirror, approval)
        return output.getvalue()

    def review(self):
        preview = self.run_mirror()
        self.assertIn("+Reviewed change\n", preview)
        self.assertIn("+++ b/SOURCE.json", preview)
        self.assertIn(self.base, preview)
        self.assertIn(self.revision, preview)
        self.assertFalse(self.requests)
        return preview.strip().split()[-1]

    def metadata(self, **overrides):
        return {"data": {"repository": {
            "isPrivate": True, "visibility": "PRIVATE", "url": "https://github.com/erikkrieg/myr.nvim",
            "ref": {"id": "synthetic-main", "target": {"oid": self.base}}, **overrides,
        }}}

    def test_identical_and_dry_run_leave_snapshot_untouched(self):
        self.assertIn("already current", self.run_mirror(revision=self.source))
        (self.mirror / "README.md").write_text("Local draft\n")
        self.review()
        self.assertEqual(git(self.mirror, "rev-parse", "HEAD"), self.base)
        self.assertEqual((self.mirror / "README.md").read_text(), "Local draft\n")

    def test_cli_defaults_to_local_review_and_rejects_conflicting_flags(self):
        command = ["distribute.py", "publish-neovim", "--mirror", str(self.mirror),
                   "--revision", self.revision]
        for options in ([], ["--dry-run"]):
            with patch("sys.argv", command + options), redirect_stdout(io.StringIO()) as output:
                distribute.main()
            self.assertIn("Approval for this update:", output.getvalue())
        for options in (["--dry-run", "--approve", "token"], ["--app", "token"]):
            with patch("sys.argv", command + options), redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as rejection:
                    distribute.main()
            self.assertEqual(rejection.exception.code, 2)
        self.assertFalse(self.requests)

    def test_refuses_extra_missing_changed_and_colliding_paths(self):
        readme = self.mirror / "README.md"
        for problem in ("extra", "missing", "changed", "symlink", "executable", "directory"):
            with self.subTest(problem=problem):
                if problem == "extra":
                    (self.mirror / "manual.txt").write_text("Preserve this file\n")
                elif problem == "missing":
                    readme.unlink()
                elif problem == "changed":
                    readme.write_text("Manual edit\n")
                elif problem == "symlink":
                    readme.unlink()
                    readme.symlink_to("SOURCE.json")
                elif problem == "executable":
                    readme.chmod(0o755)
                else:
                    readme.unlink()
                    readme.mkdir()
                    (readme / "notes").write_text("Private note\n")
                head = snapshot(self.mirror)
                with self.assertRaisesRegex(ValueError, "mirror|Mirror"):
                    self.run_mirror()
                self.assertEqual(git(self.mirror, "rev-parse", "HEAD"), head)
                self.assertEqual(git(self.mirror, "status", "--porcelain"), "")
                git(self.mirror, "restore", "--worktree", "--staged", f"--source={self.base}", ".")
        self.assertFalse(self.requests)

    def test_manifest_must_match_original_source_even_if_rehashed(self):
        path = self.mirror / "SOURCE.json"
        original = path.read_bytes()
        for problem in ("repository", "version", "missing hash", "extra hash", "rehashed"):
            with self.subTest(problem=problem):
                manifest = json.loads(original)
                if problem == "repository":
                    manifest["repository"] = "https://example.invalid/other"
                elif problem == "version":
                    manifest["catalogVersion"] = 99
                elif problem == "missing hash":
                    del manifest["sha256"]["README.md"]
                elif problem == "extra hash":
                    manifest["sha256"]["extra"] = "0" * 64
                else:
                    (self.mirror / "README.md").write_bytes(b"Manual edit")
                    manifest["sha256"]["README.md"] = hashlib.sha256(b"Manual edit").hexdigest()
                path.write_text(json.dumps(manifest, indent=2) + "\n")
                snapshot(self.mirror)
                with self.assertRaisesRegex(ValueError, "provenance|differs"):
                    self.run_mirror()
        self.assertFalse(self.requests)

    def test_refuses_missing_malformed_or_symbolic_provenance(self):
        path = self.mirror / "SOURCE.json"
        symbolic = json.loads(path.read_bytes())
        symbolic["revision"] = "HEAD"
        for contents in (json.dumps(symbolic), "{", "[]", None):
            with self.subTest(contents=contents):
                if contents is None:
                    path.unlink()
                else:
                    path.write_text(contents)
                snapshot(self.mirror)
                with self.assertRaises(ValueError):
                    self.run_mirror()
        self.assertFalse(self.requests)

    def test_only_exact_destination_and_reviewed_pair_can_contact_github(self):
        token = self.review()
        with self.assertRaisesRegex(ValueError, "Only"):
            distribute.publish_plugin("other/myr.nvim", self.revision, self.mirror, token)
        with self.assertRaisesRegex(ValueError, "Approval"):
            self.run_mirror("yes")
        (distribute.ROOT / "editors/neovim/README.md").write_text("Different change\n")
        snapshot(distribute.ROOT)
        with self.assertRaisesRegex(ValueError, "Approval"):
            self.run_mirror(token)
        git(self.mirror, "commit", "-qm", "Different parent", "--allow-empty")
        with self.assertRaisesRegex(ValueError, "Approval"):
            self.run_mirror(token, self.revision)
        self.assertFalse(self.requests)

    def test_private_identity_and_unchanged_main_required_before_write(self):
        token = self.review()
        for override in (
            {"isPrivate": False}, {"isPrivate": "true"}, {"visibility": "INTERNAL"},
            {"url": "https://example.invalid"}, {"ref": None},
            {"ref": {"id": "stale", "target": {"oid": "0" * 40}}},
        ):
            with self.subTest(override=override):
                self.replies.append(lambda: self.metadata(**override))
                with self.assertRaises(ValueError):
                    self.run_mirror(token)
                self.assertIn("query(", self.requests[-1]["query"])

    def test_approved_update_contains_only_changed_files_and_expected_parent(self):
        token = self.review()
        self.replies = [self.metadata, lambda: {"data": {"createCommitOnBranch": {"commit": {"oid": "a" * 40}}}}]
        self.run_mirror(token)
        check, write = self.requests
        self.assertEqual(check["variables"], {
            "owner": "erikkrieg", "name": "myr.nvim", "ref": "refs/heads/main",
        })
        self.assertIn("createCommitOnBranch", write["query"])
        update = write["variables"]["input"]
        self.assertEqual(update["branch"], {"id": "synthetic-main"})
        self.assertEqual(update["expectedHeadOid"], self.base)
        self.assertEqual(set(update["fileChanges"]), {"additions"})
        additions = {item["path"]: base64.b64decode(item["contents"])
                     for item in update["fileChanges"]["additions"]}
        self.assertEqual(set(additions), {"README.md", "SOURCE.json"})
        self.assertEqual(additions["README.md"], b"Reviewed change\n")
        self.assertEqual(json.loads(additions["SOURCE.json"])["revision"], self.revision)

    def test_concurrent_commit_after_private_check_cannot_be_overwritten(self):
        token = self.review()

        def race():
            (self.mirror / "notes").write_text("Concurrent edit\n")
            new_head = snapshot(self.mirror)
            expected = self.requests[-1]["variables"]["input"]["expectedHeadOid"]
            self.assertEqual(expected, self.base)
            self.assertNotEqual(expected, new_head)
            return {"errors": [{"message": "Expected head no longer current"}]}

        self.replies = [self.metadata, race]
        with self.assertRaisesRegex(ValueError, "rejected"):
            self.run_mirror(token)
        self.assertEqual(len(self.requests), 2)
        self.assertEqual(git(self.mirror, "show", "main:notes"), "Concurrent edit")


if __name__ == "__main__":
    unittest.main()
