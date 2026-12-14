"""Synthetic archives and process doubles only. No executable fixture is launched."""

import hashlib
import io
import json
import os
from pathlib import Path
import stat
import subprocess
import tarfile
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import verify_distribution as verify


LINUX = "x86_64-unknown-linux-gnu"
MAC = "aarch64-apple-darwin"
REVISION = "a" * 40
COMPILER = ("rustc 1.90.0 (bbbbbbbbb 2025-09-14)\n"
            f"commit-hash: {'b' * 40}\nhost: {LINUX}\nrelease: 1.90.0\n")
IDENTITY = {"revision": REVISION, "version": "0.1.0", "catalogVersion": 6,
            "rustMinimum": "1.90", "neovimMinimum": "0.11"}
ELF = bytes.fromhex("7f454c46 02010100 00000000 00000000 03003e00") + bytes(12)
MACH = bytes.fromhex("cffaedfe 0c000001 00000000 02000000") + bytes(16)
ELF_INFO = """
      [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]
 0x0000000000000001 (NEEDED)             Shared library: [libc.so.6]
"""
LDD = """
    linux-vdso.so.1 (0x1234)
    libc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x1234)
    /lib64/ld-linux-x86-64.so.2 (0x1234)
""".strip()
OTOOL = """
Load command 5
          cmd LC_LOAD_DYLINKER
      cmdsize 32
         name /usr/lib/dyld (offset 12)
Load command 8
          cmd LC_LOAD_DYLIB
      cmdsize 56
         name /usr/lib/libSystem.B.dylib (offset 24)
"""


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return json.dumps(value).encode()


def archive(path, files, modes=None, duplicate=False, link=None):
    with tarfile.open(path, "w:gz") as output:
        names = list(files)
        for name in names + names[:int(duplicate)]:
            member = tarfile.TarInfo(path.name[:-7] + "/" + name)
            member.mode = (modes or {}).get(name, 0o755 if name.startswith("bin/") else 0o644)
            if name == link:
                member.type, member.linkname = tarfile.SYMTYPE, "other"
            else:
                member.size = len(files[name])
            output.addfile(member, io.BytesIO(files[name]))
    pin = digest(path.read_bytes())
    path.with_suffix(".gz.sha256").write_text(f"{pin}  {path.name}\n")
    return pin


def package(payload, **metadata):
    manifest = {**IDENTITY, "repository": "https://github.com/erikkrieg/myr",
                "sha256": {name: digest(data) for name, data in payload.items()}, **metadata}
    return {**payload, "SOURCE.json": encode(manifest)}


class NativeDistribution(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.args = SimpleNamespace(tools=self.root / "tools.tar.gz", neovim=self.root / "myr.nvim.tar.gz",
                                    expect=self.root / "release.json", compiler_info=self.root / "compiler",
                                    readelf=Path("/usr/bin/readelf"), ldd=Path("/usr/bin/ldd"),
                                    nvim=Path("/trusted/nvim"))
        self.args.compiler_info.write_text(COMPILER)
        licenses = {"LICENSE-MIT": b"MIT", "LICENSE-APACHE": b"Apache"}
        self.tools = {**licenses, "licenses/Catppuccin.txt": b"palette", "licenses/Dracula.txt": b"palette",
                      "bin/myr-config": ELF, "bin/myr-lsp": ELF}
        self.runtime = {**licenses, **{name: b"runtime" for name in (
            "README.md", "ftdetect/myr.vim", "syntax/myr.vim", "lua/myr/init.lua",
            "lua/myr/health.lua", "ftplugin/myr.lua", "lsp/myr.lua", "doc/myr.txt")}}
        path = "THIRD-PARTY/example-1.0.0/LICENSE"
        packages = [{"name": name, "version": "0.1.0", "license": "MIT",
                     "source": "workspace", "sha256": {}} for name in ("myr-language", "myr-lsp")]
        packages.append({"name": "example", "version": "1.0.0", "license": "MIT",
                         "source": "registry", "sha256": {path: digest(b"notice")}})
        inventory = encode({"format": 1, "roots": ["myr-language", "myr-lsp"], "packages": packages})
        self.tools.update({verify.INVENTORY: inventory, path: b"notice"})
        self.expected = {**IDENTITY, "target": LINUX, "linkage": "relocatable",
                         "rustcRelease": "1.90.0", "rustcCommit": "b" * 40,
                         "toolsSha256": archive(self.args.tools, package(self.tools, target=LINUX)),
                         "neovimSha256": archive(self.args.neovim, package(self.runtime)),
                         "noticeInventorySha256": digest(inventory)}
        self.mock(verify.subprocess, "Popen", side_effect=AssertionError("Unexpected process"))
        self.mock(verify, "native_target", return_value=LINUX)
        self.execute = self.mock(verify, "run", side_effect=self.fake_run)
        factory = tempfile.TemporaryDirectory
        self.mock(verify.tempfile, "TemporaryDirectory",
                  side_effect=lambda **kw: factory(prefix=kw["prefix"], dir=self.root))

    def mock(self, obj, name, **options):
        replacement = patch.object(obj, name, **options)
        self.addCleanup(replacement.stop)
        return replacement.start()

    def check(self):
        self.args.expect.write_bytes(encode(self.expected))
        return verify.verify(self.args)

    def fake_run(self, command, cwd, env, timeout):
        root = cwd.parent
        self.assertEqual(cwd.name, "work")
        self.assertEqual(root.parent, self.root)
        self.assertEqual(env["PATH"], f"{root}/tools/bin:/usr/bin:/bin")
        self.assertFalse({"VIMINIT", "VIMRUNTIME", "LD_LIBRARY_PATH", "CARGO_HOME"} & env.keys())
        for key in ("HOME", "TMPDIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME",
                    "XDG_CACHE_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS", "XDG_RUNTIME_DIR"):
            self.assertEqual(Path(env[key]).parent, root)
            self.assertTrue(Path(env[key]).is_dir())
        executable = Path(command[0])
        if executable == self.args.readelf:
            return ELF_INFO
        if executable == self.args.ldd:
            return LDD
        if executable == self.args.nvim:
            self.assertEqual(command[1:9], ["--headless", "-u", "NONE", "-i", "NONE", "-n",
                                            "--noplugin", "-l"])
            self.assertTrue(command[9].is_file())
            self.assertEqual(command[10:12], [root / "neovim", root / "tools/bin/myr-lsp"])
            self.assertEqual(command[12:], [f"0.1.0 ({REVISION}; catalog 6)", "0.11"])
            self.assertEqual(stat.S_IMODE((root / "neovim/doc/myr.txt").stat().st_mode), 0o644)
            return "myr editor ok"
        self.assertEqual(executable.parent, root / "tools/bin")
        self.assertEqual(stat.S_IMODE(executable.stat().st_mode), 0o755)
        if command[1] == "--version":
            return f"{executable.name} 0.1.0 ({REVISION}; catalog 6)"
        if command[1] == "--help":
            return f"{executable.name} options"
        self.assertEqual(command, [root / "tools/bin/myr-config", "check", cwd / "sample.myr"])
        self.assertIn("screen Main [records]", command[2].read_text())
        return "Valid syntax and local checks (no application catalog supplied)"

    def test_extracted_pair_runs_in_private_environment_and_reports_inventory(self):
        poison = {key: "untrusted" for key in ("HOME", "PATH", "VIMINIT", "VIMRUNTIME",
                                                "LD_LIBRARY_PATH", "CARGO_HOME", "TMPDIR")}
        with patch.dict(os.environ, poison):
            report = self.check()
        self.assertEqual(report["release"], self.expected)
        self.assertEqual(report["compilerInfoSha256"], digest(COMPILER.encode()))
        self.assertEqual(report["notices"], "inventory verified")
        self.assertEqual(set(report["native"]), {"myr-lsp", "myr-config"})
        self.assertEqual(report["files"]["tools"]["bin/myr-lsp"], {"sha256": digest(ELF), "mode": "0755"})
        self.assertEqual(self.execute.call_args.args[0][0], self.args.nvim)
        self.assertFalse(self.execute.call_args.args[1].exists())

    def test_rejects_missing_extra_unsafe_duplicate_link_and_permissions_before_execution(self):
        for files, options in [
            ({k: v for k, v in self.tools.items() if k != "bin/myr-lsp"}, {}),
            ({k: v for k, v in self.tools.items() if k != "licenses/Dracula.txt"}, {}),
            ({**self.tools, "bin/third": ELF}, {}),
            ({**self.tools, "../escape": ELF}, {}),
            (self.tools, {"duplicate": True}),
            (self.tools, {"link": "bin/myr-config"}),
            (self.tools, {"modes": {"bin/myr-config": 0o644}}),
            (self.tools, {"modes": {"bin/myr-lsp": 0o4755}}),
            (self.tools, {"modes": {"LICENSE-MIT": 0o755}}),
        ]:
            with self.subTest(files=list(files), options=options):
                self.expected["toolsSha256"] = archive(self.args.tools, package(files, target=LINUX), **options)
                with self.assertRaises(ValueError):
                    self.check()
        self.execute.assert_not_called()

    def test_runtime_provenance_hashes_and_payload_are_mandatory(self):
        for files in [package(self.runtime, revision="b" * 40), package(self.runtime, catalogVersion=7),
                      package(self.runtime, version="0.2.0"), package(self.runtime, repository="other"),
                      package({**self.runtime, "plugin/extra.lua": b"extra"}),
                      {**package(self.runtime), "doc/myr.txt": b"edited"},
                      package({**self.runtime, "LICENSE-MIT": b"different"})]:
            self.expected["neovimSha256"] = archive(self.args.neovim, files)
            with self.assertRaises(ValueError):
                self.check()
        self.execute.assert_not_called()

    def test_archive_pins_and_sidecar_filename(self):
        self.expected["toolsSha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "checksum"):
            self.check()
        self.expected["toolsSha256"] = digest(self.args.tools.read_bytes())
        self.args.tools.with_suffix(".gz.sha256").write_text(self.expected["toolsSha256"] + "  other\n")
        with self.assertRaisesRegex(ValueError, "sidecar"):
            self.check()
        self.execute.assert_not_called()

    def test_independent_identity_and_compiler(self):
        for key, value in [("target", MAC), ("revision", "development"), ("rustcCommit", "d" * 40),
                           ("rustcRelease", "1.91.0"), ("rustMinimum", "1.90.1"),
                           ("linkage", "auto"), ("revision", "b" * 40)]:
            with self.subTest(key=key), patch.dict(self.expected, {key: value}), self.assertRaises(ValueError):
                self.check()
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            verify.document('{"target":"a","target":"b"}')
        self.execute.assert_not_called()

    def test_pinned_notice_inventory_covers_exact_files(self):
        with patch.dict(self.expected, {"noticeInventorySha256": None}), self.assertRaises(ValueError):
            self.check()
        self.execute.assert_not_called()
        path = "THIRD-PARTY/example-1.0.0/LICENSE"
        files = self.tools.copy()
        self.expected["toolsSha256"] = archive(self.args.tools, package(files, target=LINUX))
        self.assertEqual(self.check()["notices"], "inventory verified")
        files[path] = b"changed"
        self.expected["toolsSha256"] = archive(self.args.tools, package(files, target=LINUX))
        with self.assertRaisesRegex(ValueError, "notice mismatch"):
            self.check()

    def test_both_native_headers_precede_any_binary_or_ldd_launch(self):
        for image in (MACH, ELF[:18] + b"\xb7\x00" + ELF[20:], b"#!/bin/sh\n", bytes(32)):
            files = package({**self.tools, "bin/myr-lsp": image}, target=LINUX)
            self.expected["toolsSha256"] = archive(self.args.tools, files)
            with self.assertRaisesRegex(ValueError, "myr-lsp"):
                self.check()
        self.execute.assert_not_called()

    def test_macos_cpu_and_loader_policy(self):
        binary = self.root / "myr-config"
        binary.write_bytes(MACH)
        binary.chmod(0o755)
        verify.check_image(binary, MAC)
        with self.assertRaises(ValueError):
            verify.check_image(binary, "x86_64-apple-darwin")
        libraries, paths = verify.mac_links(OTOOL + "    cmd LC_RPATH\n   path /nix/store/id/lib (offset 12)\n")
        self.assertEqual(libraries, ["/usr/lib/dyld", "/usr/lib/libSystem.B.dylib"])
        self.assertTrue(verify.check_paths(libraries + paths, MAC, "store"))
        with self.assertRaises(ValueError):
            verify.check_paths(libraries + paths, MAC, "relocatable")
        for bad in ("@rpath/unknown.dylib", "/build/lib.dylib", "/usr/lib/../../other/lib.dylib"):
            with self.assertRaises(ValueError):
                verify.check_paths([bad], MAC, "store")

    def test_linux_rejects_store_loader_search_and_unresolved_dependencies(self):
        for details in [ELF_INFO.replace("ld-linux-x86-64.so.2", "ld-musl-x86_64.so.1"),
                        ELF_INFO.replace("/lib64/", "/nix/store/id/lib/"),
                        ELF_INFO + " (RUNPATH) Library runpath: [/lib:/build/lib]\n",
                        ELF_INFO + " (RPATH) Library rpath: [/lib:]\n"]:
            self.execute.side_effect = [details]
            with self.assertRaises(ValueError):
                self.check()
        for output in [LDD.replace("/lib/x86_64-linux-gnu/libc.so.6", "/nix/store/id/lib/libc.so.6"),
                       LDD.replace("libc.so.6 =>", "other =>"), LDD + "\n\tlibbad => not found", ""]:
            self.execute.side_effect = [ELF_INFO, output]
            with self.assertRaises(ValueError):
                self.check()

    def test_bad_tool_identity_cli_and_editor_exit_without_marker_fail(self):
        for failing in ("--version", "check", "--headless"):
            def incomplete(command, *args):
                if command[1] == failing:
                    return ""
                return self.fake_run(command, *args)

            self.execute.side_effect = incomplete
            with self.assertRaises(ValueError):
                self.check()


class ProcessBoundary(unittest.TestCase):
    def test_native_target_requires_supported_cpu_and_os(self):
        for cpu, system, expected in [
            ("arm64", "Darwin", MAC), ("x86_64", "Linux", LINUX),
            ("x86_64", "Darwin", "x86_64-apple-darwin"),
            ("aarch64", "Linux", "aarch64-unknown-linux-gnu"),
        ]:
            with patch.object(os, "uname", return_value=SimpleNamespace(machine=cpu, sysname=system)):
                self.assertEqual(verify.native_target(), expected)
        with patch.object(os, "uname", return_value=SimpleNamespace(machine="i386", sysname="Linux")):
            with self.assertRaises(ValueError):
                verify.native_target()

    def test_timeout_stops_only_the_probe_group(self):
        with patch.object(subprocess, "Popen") as spawn, patch.object(os, "killpg") as stop:
            process = spawn.return_value.__enter__.return_value
            process.pid = 321
            process.communicate.side_effect = subprocess.TimeoutExpired("nvim", 1)
            with self.assertRaises(subprocess.TimeoutExpired):
                verify.run(["/trusted/nvim"], Path("."), {}, 1)
            self.assertTrue(spawn.call_args.kwargs["start_new_session"])
            stop.assert_called_once_with(321, verify.signal.SIGKILL)
