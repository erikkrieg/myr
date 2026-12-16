import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import notices


# Fictional, abbreviated source texts exercise marker checks and byte preservation.
MIT = b"Copyright (c) Example\nPermission is hereby granted ...\r\nSoftware is provided ...\r\n"
APACHE = b"Apache License\nVersion 2.0\nExample\nEND OF TERMS AND CONDITIONS\n"
UNICODE = b"Unicode License v3\nPermission is hereby granted for example data files.\n"
PIN = "git+https://github.com/erikkrieg/myr.git?branch=main#" + "a" * 40
INDEX = "THIRD-PARTY/inventory.json"


def mit_grant():
    license_text = (Path(__file__).resolve().parents[1] / "LICENSE-MIT").read_bytes()
    return license_text[license_text.index(b"Permission is hereby granted"):]


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


class NoticeTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.dest = self.root / "export"
        self.workspace = self.root / "workspace"
        self.metadata = {
            "version": 1, "workspace_root": str(self.workspace), "workspace_members": [],
            "packages": [], "resolve": {"nodes": []},
        }
        self.lsp = self.member("myr-lsp")
        self.cli = self.member("myr-language")
        self.layout = self.member("myr-layout")
        self.edge(self.cli, self.layout)
        self.library = self.package("example")
        self.source = Path(self.library["manifest_path"]).parent
        self.edge(self.layout, self.library, "dev", None)
        write(self.source / "LICENSE", MIT)

    def package(self, name, version="1.0.0", source=notices.REGISTRY, directory=None):
        directory = directory or self.root / "registry" / f"{name}-{version}"
        manifest = directory / "Cargo.toml"
        write(manifest, b"[package]\n")
        key = f"{source or directory.as_uri()}#{name}@{version}"
        package = {
            "id": key, "name": name, "version": version, "source": source,
            "manifest_path": str(manifest), "license": "MIT", "license_file": None,
        }
        self.metadata["packages"].append(package)
        self.metadata["resolve"]["nodes"].append({
            "id": key, "deps": [], "dependencies": [], "features": ["std", "alloc"],
        })
        return package

    def member(self, name):
        member = self.package(name, source=None, directory=self.workspace / name)
        self.metadata["workspace_members"].append(member["id"])
        return member

    def edge(self, parent, child, *kinds):
        node = next(n for n in self.metadata["resolve"]["nodes"] if n["id"] == parent["id"])
        node["dependencies"].append(child["id"])
        node["deps"].append({
            "pkg": child["id"], "name": "renamed",
            "dep_kinds": [{"kind": k, "target": "cfg(unix)"} for k in kinds or (None,)],
        })

    def test_workspace_roots_renames_mixed_kinds_and_build_closure(self):
        self.edge(self.lsp, self.library)
        build = self.package("example", "2.0.0+extra")
        write(Path(build["manifest_path"]).parent / "COPYING.md", MIT)
        self.edge(self.library, build, "build")
        self.edge(self.cli, self.package("test-only"), "dev")
        self.edge(self.member("other"), self.package("unrelated"))
        files = notices.notice_files(self.metadata)
        self.assertNotIn(str(self.root).encode(), files[INDEX])
        index = json.loads(files[INDEX])
        self.assertEqual(index["roots"], ["myr-language", "myr-lsp"])
        self.assertEqual([(p["name"], p["version"]) for p in index["packages"]], [
            ("example", "1.0.0"), ("example", "2.0.0+extra"), ("myr-language", "1.0.0"),
            ("myr-layout", "1.0.0"), ("myr-lsp", "1.0.0"),
        ])
        first, second, cli, layout, server = index["packages"]
        self.assertEqual(first["dependencies"], ["example-2.0.0+extra"])
        self.assertEqual(cli["dependencies"], ["myr-layout-1.0.0"])
        self.assertEqual(layout["source"], "workspace")
        self.assertEqual(layout["dependencies"], ["example-1.0.0"])
        self.assertEqual(server["dependencies"], layout["dependencies"])
        self.assertEqual(second["features"], ["alloc", "std"])
        self.assertIn("THIRD-PARTY/example-2.0.0+extra/COPYING.md", files)

    def test_stable_bytes_across_paths_and_order_with_hashes_and_no_overwrite(self):
        write(self.source / "NOTICE.txt", b"Original notice.\r\n")
        write(self.source / "COPYRIGHT", b"Example authors\n")
        write(self.source / "src/lib.rs", b"unrelated")
        write(self.source / "README.md", b"unrelated")
        files = notices.notice_files(self.metadata)
        self.assertEqual(set(files), {
            INDEX, "THIRD-PARTY/example-1.0.0/LICENSE", "THIRD-PARTY/example-1.0.0/COPYRIGHT",
            "THIRD-PARTY/example-1.0.0/NOTICE.txt",
        })
        self.assertEqual(files["THIRD-PARTY/example-1.0.0/LICENSE"], MIT)
        self.assertEqual(files["THIRD-PARTY/example-1.0.0/NOTICE.txt"], b"Original notice.\r\n")
        package = json.loads(files[INDEX])["packages"][0]
        digests = {path: hashlib.sha256(data).hexdigest() for path, data in files.items()}
        self.assertEqual(package["sha256"], {p: h for p, h in digests.items() if p != INDEX})
        moved = self.root / "moved"
        moved.mkdir()
        self.workspace.rename(moved / "workspace")
        (self.root / "registry").rename(moved / "registry")
        metadata = json.loads(json.dumps(self.metadata).replace(str(self.root), str(moved)))
        metadata["packages"].reverse()
        metadata["resolve"]["nodes"].reverse()
        for node in metadata["resolve"]["nodes"]:
            node["features"].reverse()
        self.assertEqual(notices.export_notices(self.dest, metadata), digests)
        self.assertEqual({p: (self.dest / p).read_bytes() for p in files}, files)
        with self.assertRaises(FileExistsError):
            notices.export_notices(self.dest, metadata)
        self.assertEqual((self.dest / INDEX).read_bytes(), files[INDEX])

    def test_exact_expression_and_all_texts_including_alternatives_and_unicode(self):
        self.library["license"] = "(MIT OR Apache-2.0) AND Unicode-3.0"
        with self.assertRaisesRegex(ValueError, "Apache-2.0, Unicode-3.0"):
            notices.notice_files(self.metadata)
        write(self.source / "LICENSE-APACHE", APACHE)
        with self.assertRaisesRegex(ValueError, "text for Unicode-3.0"):
            notices.notice_files(self.metadata)
        write(self.source / "licenses/Unicode-3.0.txt", UNICODE)
        self.library["license_file"] = "licenses/Unicode-3.0.txt"
        files = notices.notice_files(self.metadata)
        self.assertEqual(files["THIRD-PARTY/example-1.0.0/licenses/Unicode-3.0.txt"], UNICODE)
        self.assertEqual(json.loads(files[INDEX])["packages"][0]["license"], self.library["license"])
        self.library["license"] = "MIT/Apache-2.0"
        self.library["license_file"] = str(self.source / "LICENSE")
        index = json.loads(notices.notice_files(self.metadata)[INDEX])
        self.assertEqual(index["packages"][0]["license"], "MIT/Apache-2.0")

    def test_complete_mit_alternative_preserves_declaration_files_and_choice(self):
        grant = b"Copyright (c) Example\r\n" + mit_grant().replace(b"\n", b"\r\n")
        write(self.source / "LICENSE", grant)
        write(self.source / "NOTICE", b"Example attribution")
        apache = b"Apache License\nVersion 2.0\n"
        write(self.source / "LICENSE-APACHE", apache)
        for expression in ("MIT OR Apache-2.0", "Apache-2.0 OR MIT", "MIT/Apache-2.0",
                           "Apache-2.0/MIT", "Unlicense OR MIT"):
            with self.subTest(expression=expression):
                self.library["license"] = expression
                files = notices.notice_files(self.metadata)
                entry = json.loads(files[INDEX])["packages"][0]
                self.assertEqual(entry["license"], expression)
                self.assertEqual(entry["selected_license"], "MIT")
                path = "THIRD-PARTY/example-1.0.0/LICENSE"
                self.assertEqual(entry["selected_license_file"], path)
                self.assertEqual(files[path], grant)
                self.assertEqual(entry["sha256"][path], hashlib.sha256(grant).hexdigest())
                self.assertEqual(files[path + "-APACHE"], apache)
                self.assertEqual(files["THIRD-PARTY/example-1.0.0/NOTICE"], b"Example attribution")
        self.library["license"] = "MIT OR Apache-2.0"
        write(self.source / "LICENSE-APACHE", APACHE)
        entry = json.loads(notices.notice_files(self.metadata)[INDEX])["packages"][0]
        self.assertNotIn("selected_license", entry)

    def test_mit_alternative_requires_one_complete_eligible_text(self):
        grant = mit_grant()
        self.library["license"] = "MIT OR Apache-2.0"
        write(self.source / "NOTICE", grant)
        write(self.source / "LICENSE-THIRD-PARTY", grant)
        for data in (MIT, grant[:-20], grant.replace(b"modify", b"delete"), b"See LICENSE-MIT"):
            with self.subTest(data=data[:30]), self.assertRaisesRegex(ValueError, "Apache-2.0"):
                write(self.source / "LICENSE", data)
                notices.export_notices(self.dest, self.metadata)
        self.assertFalse(self.dest.exists())

    def test_complete_mit_does_not_relax_compound_or_unknown_declarations(self):
        write(self.source / "LICENSE", mit_grant())
        for expression in ("(MIT OR Apache-2.0) AND Unicode-3.0",
                           "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
                           "MIT OR LicenseRef-Unreviewed", "MPL-2.0 OR MIT"):
            with self.subTest(expression=expression), self.assertRaises(ValueError):
                self.library["license"] = expression
                notices.notice_files(self.metadata)

    def test_detached_ident_case_attribution_cannot_be_omitted_or_substituted(self):
        self.library.update(name="ident_case", version="1.0.1", license="MIT/Apache-2.0")
        write(self.source / "LICENSE", b"MIT License\n\n" + mit_grant())
        with self.assertRaisesRegex(ValueError, "lib.rs"):
            notices.notice_files(self.metadata)
        write(self.source / "src/lib.rs", b"// Copyright Example\n// Changed\n\nfn example() {}\n")
        with self.assertRaisesRegex(ValueError, "changed ident_case"):
            notices.notice_files(self.metadata)

    def test_mpl_title_excerpts_and_badges_are_insufficient(self):
        self.library["license"] = "MPL-2.0"
        for data in (b"MPL-2.0", b"Mozilla Public License Version 2.0\n"
                     b"3.2. Distribution of Executable Form\nExhibit A\nExhibit B\n"):
            with self.subTest(data=data), self.assertRaisesRegex(ValueError, "text for MPL-2.0"):
                write(self.source / "LICENSE", data)
                notices.notice_files(self.metadata)

    def test_workspace_cannot_claim_mpl_without_evidence(self):
        self.cli["license"] = "MPL-2.0"
        with self.assertRaisesRegex(ValueError, "registry sources only"):
            notices.notice_files(self.metadata)

    def test_missing_triple_license_texts_block_the_entire_export(self):
        for name in ("first", "second"):
            package = self.package(name)
            package["license"] = "Zlib OR Apache-2.0 OR MIT"
            write(Path(package["manifest_path"]).parent / "README.md", b"[License](../../LICENSE.md)")
            self.edge(self.cli, package)
        with self.assertRaises(ValueError) as caught:
            notices.export_notices(self.dest, self.metadata)
        for name in ("first", "second"):
            self.assertIn(f"{name}-1.0.0: Missing or unrecognized license text for Apache-2.0, MIT, Zlib",
                          str(caught.exception))
        self.assertFalse(self.dest.exists())

    def test_reports_all_unresolved_packages_before_writing(self):
        self.library["license"] = "MIT OR LicenseRef-Unreviewed"
        missing = self.package("absent")
        missing["license"] = None
        self.edge(self.cli, missing)
        self.edge(self.cli, self.package("unknown", source=None))
        self.edge(self.cli, self.package("bare"))
        with self.assertRaises(ValueError) as caught:
            notices.export_notices(self.dest, self.metadata)
        for detail in ["example-1.0.0", "MIT OR LicenseRef-Unreviewed", "absent-1.0.0",
                       "unknown-1.0.0", "Unreviewed source", "bare-1.0.0", "text for MIT"]:
            self.assertIn(detail, str(caught.exception))
        self.assertFalse(self.dest.exists())

    def test_declared_files_must_be_present_and_contained(self):
        write(self.root / "outside.txt", MIT)
        for path in ("COPYING", "../../outside.txt", str(self.root / "outside.txt"), "Cargo.toml"):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "license_file"):
                self.library["license_file"] = path
                notices.notice_files(self.metadata)

    def test_rejects_empty_binary_stubs_and_notice_only(self):
        write(self.source / "NOTICE", MIT)
        write(self.source / "LICENSE-THIRD-PARTY", MIT)
        for data in (b"", b" \n", MIT + b"\x00", MIT + b"\xff", b"See the website."):
            with self.subTest(data=data), self.assertRaises(ValueError):
                write(self.source / "LICENSE", data)
                notices.notice_files(self.metadata)

    def test_rejects_symlinks_and_unlisted_notice_files(self):
        write(self.root / "outside/NOTICE", b"not in the package")
        link = self.source / "NOTICE"
        link.symlink_to(self.root / "outside/NOTICE")
        with self.assertRaisesRegex(ValueError, "regular notice"):
            notices.notice_files(self.metadata)
        link.unlink()
        directory = self.source / "licenses"
        directory.symlink_to(self.root / "outside", target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "Symlink"):
            notices.notice_files(self.metadata)
        directory.unlink()
        write(self.source / "LICENSE-private.key", b"unrelated")
        with self.assertRaisesRegex(ValueError, "Unrecognized notice"):
            notices.notice_files(self.metadata)


    def test_refuses_unreviewed_registries_and_unpinned_git(self):
        for source in ("registry+https://example.invalid", PIN.split("#")[0], PIN + "0"):
            with self.subTest(source=source), self.assertRaisesRegex(ValueError, "Unreviewed source"):
                self.library["source"] = source
                notices.notice_files(self.metadata)

    def test_apps_use_pinned_framework_texts_and_palettes(self):
        app = self.member("fictional-app")
        repo = self.root / "checkout"
        framework = self.package("myr-layout", source=PIN, directory=repo / "crates/myr-layout")
        self.edge(app, framework)
        framework["license"] = "MIT OR Apache-2.0"
        write(repo / "LICENSE-APACHE", APACHE)
        write(repo / "LICENSE-MIT", MIT)
        for palette in ("Catppuccin", "Dracula"):
            write(repo / f"crates/myr-layout/licenses/{palette}.txt", b"Fictional palette credit")
        files = notices.notice_files(self.metadata, ["fictional-app"])
        self.assertEqual(set(files), {
            INDEX, "THIRD-PARTY/myr-layout-1.0.0/framework/LICENSE-APACHE",
            "THIRD-PARTY/myr-layout-1.0.0/framework/LICENSE-MIT",
            "THIRD-PARTY/myr-layout-1.0.0/licenses/Catppuccin.txt",
            "THIRD-PARTY/myr-layout-1.0.0/licenses/Dracula.txt",
        })
        self.assertEqual(json.loads(files[INDEX])["packages"][1]["source"], PIN)
        (repo / "LICENSE-MIT").unlink()
        with self.assertRaisesRegex(ValueError, "text for MIT"):
            notices.notice_files(self.metadata, ["fictional-app"])
        write(repo / "LICENSE-MIT", mit_grant())
        (repo / "LICENSE-APACHE").unlink()
        with self.assertRaisesRegex(ValueError, "text for Apache-2.0"):
            notices.notice_files(self.metadata, ["fictional-app"])

    def test_bad_graph_and_unsafe_names_fail_closed(self):
        with self.assertRaisesRegex(ValueError, "workspace package"):
            notices.notice_files(self.metadata, ["example"])
        with self.assertRaisesRegex(ValueError, "resolved Cargo"):
            notices.notice_files({**self.metadata, "resolve": None})
        self.library["name"] = "../escape"
        with self.assertRaisesRegex(ValueError, "Unsafe"):
            notices.notice_files(self.metadata)
        self.library["name"] = "myr-layout"
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            notices.notice_files(self.metadata)
        self.library["name"] = "example"
        nodes = self.metadata["resolve"]["nodes"]
        kinds = nodes[2]["deps"][0]["dep_kinds"]
        kinds[0]["kind"] = "unrecognized"
        with self.assertRaisesRegex(ValueError, "dependency kind"):
            notices.notice_files(self.metadata)
        kinds.clear()
        with self.assertRaisesRegex(ValueError, "Missing dependency kinds"):
            notices.notice_files(self.metadata)
        kinds.append({"kind": None})
        nodes.pop()
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            notices.notice_files(self.metadata)

    def test_cli_stdin_and_metadata_file_with_repeatable_package(self):
        data = json.dumps(self.metadata).encode()
        source = self.root / "metadata.json"
        write(source, data)
        script = [sys.executable, "-IB", notices.__file__]
        subprocess.run([*script, self.dest], input=data, check=True)
        other = self.root / "second"
        subprocess.run([*script, other, "--metadata", source, "-p", "myr-language", "-p", "myr-lsp"],
                       check=True)
        self.assertEqual((self.dest / INDEX).read_bytes(), (other / INDEX).read_bytes())

    def test_missing_edge_cannot_silently_drop_a_package(self):
        self.metadata["resolve"]["nodes"][2]["deps"].clear()
        with self.assertRaisesRegex(ValueError, "Inconsistent"):
            notices.notice_files(self.metadata)

    def test_failed_write_leaves_no_partial_bundle(self):
        with patch.object(Path, "write_bytes", side_effect=OSError("synthetic write failure")):
            with self.assertRaisesRegex(OSError, "synthetic write failure"):
                notices.export_notices(self.dest, self.metadata)
        self.assertEqual(list(self.dest.iterdir()), [])
