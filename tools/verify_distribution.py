"""Check a trusted owner-built pair of Myr archives on the target host.

Run this standalone script with python3 -I -B outside the checkout and build
shell. Keep the original archive names and adjacent .tar.gz.sha256 files.
Use only reviewed local inputs. This executes the extracted tools and runtime
in a temporary directory with fresh HOME, XDG and PATH. It is not a sandbox.

Supply an independent owner record with exactly these fields, replacing the
placeholders with lowercase hexadecimal hashes from the reviewed build.

{
  "revision": "<full release commit>", "version": "0.1.0", "catalogVersion": 6,
  "rustMinimum": "1.90", "neovimMinimum": "0.11",
  "target": "aarch64-apple-darwin", "linkage": "relocatable",
  "rustcRelease": "1.90.0", "rustcCommit": "<full rustc commit>",
  "toolsSha256": "<tools archive SHA-256>",
  "neovimSha256": "<runtime archive SHA-256>",
  "noticeInventorySha256": "<THIRD-PARTY/inventory.json SHA-256>"
}

Include project licenses, palette attribution and a reviewed dependency
inventory. Keep the JSON result with the build record.

Run once per native ARM64 or x86-64 macOS or GNU/Linux target. "relocatable"
permits system libraries only. "store" also permits /nix/store dependencies
on the test machine. The report records observed linkage. Compiler identity
comes from the saved build log. This check cannot authenticate the builder,
establish license completeness or prove compatibility with other hosts.
"""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import signal
import stat
import struct
import subprocess
import tarfile
import tempfile

SOURCE = "https://github.com/erikkrieg/myr"
LICENSES = {"LICENSE-MIT", "LICENSE-APACHE"}
BINARIES = ("bin/myr-config", "bin/myr-lsp")
TOOLS = LICENSES | {*BINARIES, "licenses/Catppuccin.txt", "licenses/Dracula.txt"}
RUNTIME = LICENSES | {
    "README.md", "ftdetect/myr.vim", "syntax/myr.vim", "ftplugin/myr.lua",
    "doc/myr.txt", "lua/myr/init.lua", "lua/myr/health.lua", "lsp/myr.lua",
}
INVENTORY = "THIRD-PARTY/inventory.json"
IDENTITY = {"revision", "version", "catalogVersion", "rustMinimum", "neovimMinimum"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "Duplicate field")
        result[key] = value
    return result


def document(data):
    value = json.loads(data, object_pairs_hook=unique)
    require(isinstance(value, dict), "Expected a JSON object")
    return value


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def native_target():
    host = os.uname()
    cpu = {"arm64": "aarch64", "aarch64": "aarch64", "x86_64": "x86_64"}
    system = {"Darwin": "apple-darwin", "Linux": "unknown-linux-gnu"}
    require(host.machine in cpu and host.sysname in system, "Unsupported native host")
    return f"{cpu[host.machine]}-{system[host.sysname]}"


def version_numbers(version):
    match = re.fullmatch(r"([0-9]+)\.([0-9]+)(?:\.([0-9]+))?(?:[-+][\w.-]+)?", version)
    require(match, "Invalid release version")
    return tuple(map(int, match.groups("0")))


def expectations(record, compiler):
    expected = document(record)
    require(expected.keys() == IDENTITY | {
        "target", "linkage", "toolsSha256", "neovimSha256", "noticeInventorySha256",
        "rustcRelease", "rustcCommit",
    }, "Unexpected or missing release fields")
    require(expected["target"] == native_target(), "Use a native host for the expected target")
    require(expected["linkage"] in ("relocatable", "store"), "Unknown linkage policy")
    require(re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", expected["revision"]),
            "Expected a full clean release commit")
    require(type(expected["catalogVersion"]) is int and expected["catalogVersion"] > 0,
            "Invalid catalog version")
    version_numbers(expected["version"])
    version_numbers(expected["neovimMinimum"])
    require(version_numbers(expected["rustcRelease"]) >= version_numbers(expected["rustMinimum"]),
            "Build compiler is older than the declared minimum")
    require(re.fullmatch(r"[0-9a-f]{40}", expected["rustcCommit"]), "Expected full rustc commit")
    for field in ("toolsSha256", "neovimSha256", "noticeInventorySha256"):
        require(isinstance(expected[field], str) and re.fullmatch(r"[0-9a-f]{64}", expected[field]),
                f"Invalid {field}")
    lines = compiler.splitlines()
    fields = unique(line.split(": ", 1) for line in lines[1:] if ": " in line)
    require(lines and lines[0].startswith(f"rustc {expected['rustcRelease']} ")
            and fields.get("host") == expected["target"]
            and fields.get("release") == expected["rustcRelease"]
            and fields.get("commit-hash") == expected["rustcCommit"], "Build compiler mismatch")
    return expected


def notice_paths(files, pin):
    require(INVENTORY in files and sha256(files[INVENTORY]) == pin, "Notice inventory mismatch")
    inventory = document(files[INVENTORY])
    roots = {"myr-language", "myr-lsp"}
    require(inventory["format"] == 1 and set(inventory["roots"]) == roots, "Wrong notice roots")
    paths = {INVENTORY}
    for package in inventory["packages"]:
        prefix = f"THIRD-PARTY/{package['name']}-{package['version']}/"
        require(package["license"] and isinstance(package["sha256"], dict)
                and (package["sha256"] or package["source"] == "workspace"),
                "Missing dependency notices")
        if package["source"] == "workspace":
            roots.discard(package["name"])
        for name, digest in package["sha256"].items():
            require(name.startswith(prefix) and name not in paths and name in files
                    and sha256(files[name]) == digest, "Dependency notice mismatch")
            paths.add(name)
    require(not roots and len(paths) > 1, "Incomplete binary notice inventory")
    return paths


def unpack(archive, destination, expected, product):
    pin = expected[product + "Sha256"]
    data = archive.read_bytes()
    require(archive.name.endswith(".tar.gz") and sha256(data) == pin,
            f"{product} archive checksum mismatch")
    sidecar = archive.with_name(archive.name + ".sha256")
    require(sidecar.read_bytes() == f"{pin}  {archive.name}\n".encode(), "Wrong checksum sidecar")
    stem = archive.name.removesuffix(".tar.gz")
    require(stem not in ("", ".", ".."), "Invalid archive root")
    prefix = stem + "/"
    files, modes = {}, {}
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as package:
        for entry in package:
            name = entry.name.removeprefix(prefix)
            require(entry.name.startswith(prefix) and entry.type == tarfile.REGTYPE
                    and re.fullmatch(r"[\w.+/-]+", name, re.ASCII)
                    and not {"", ".", ".."}.intersection(name.split("/"))
                    and name not in files, f"Unsafe or duplicate {product} member")
            require(entry.mode == (0o755 if name in BINARIES else 0o644), f"Wrong archive mode for {name}")
            modes[name] = entry.mode
            files[name] = package.extractfile(entry).read()
            require(files[name].strip(), f"Empty file {name}")

    identity = {key: expected[key] for key in IDENTITY}
    if product == "tools":
        paths = TOOLS | notice_paths(files, expected["noticeInventorySha256"])
        identity["target"] = expected["target"]
    else:
        paths = RUNTIME
    require(files.keys() == paths | {"SOURCE.json"}, f"Unexpected {product} file inventory")
    hashes = {name: sha256(data) for name, data in files.items()}
    manifest = document(files["SOURCE.json"])
    require(type(manifest.get("catalogVersion")) is int and manifest == {
        **identity, "repository": SOURCE, "sha256": {name: hashes[name] for name in paths},
    }, f"{product} provenance or file hashes differ")

    # Only materialize reviewed regular files. Never restore archive links, owners or timestamps.
    destination.mkdir()
    for name, data in files.items():
        path = destination / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as output:
            output.write(data)
        path.chmod(modes[name])
        require(stat.S_IMODE(path.stat().st_mode) == modes[name] and sha256(path.read_bytes()) == hashes[name],
                f"Extracted mode or bytes differ for {name}")
    return {name: {"sha256": digest, "mode": f"{modes[name]:04o}"}
            for name, digest in hashes.items()}


def check_image(binary, target):
    with binary.open("rb") as stream:
        header = stream.read(32)
    require(len(header) == 32 and os.access(binary, os.X_OK), f"Cannot execute {binary.name}")
    arm = target.startswith("aarch64-")
    if target.endswith("-darwin"):
        magic, cpu, _, kind = struct.unpack_from("<4I", header)
        valid = magic == 0xFEEDFACF and cpu == (0x100000C if arm else 0x1000007) and kind == 2
    else:
        kind, cpu = struct.unpack_from("<HH", header, 16)
        valid = header[:7] == b"\x7fELF\x02\x01\x01" and kind in (2, 3) and cpu == (183 if arm else 62)
    require(valid, f"{binary.name} is not a native {target} executable")


def check_paths(paths, target, policy):
    roots = ("/usr/lib/", "/System/Library/") if target.endswith("-darwin") else (
        "/lib/", "/lib64/", "/usr/lib/", "/usr/lib64/",
    )
    store = False
    for name in paths:
        require(name.startswith("/") and ".." not in Path(name).parts, "Non-absolute library path")
        for path in (name, str(Path(name).resolve())):
            if path.startswith("/nix/store/"):
                require(policy == "store", "Relocatable archive depends on the Nix store")
                store = True
            else:
                require((path.rstrip("/") + "/").startswith(roots), "Non-system library path")
    return store


def mac_links(output):
    libraries, search = [], []
    for block in re.split(r"(?m)^\s*cmd ", output)[1:]:
        command = block.splitlines()[0].strip()
        require(command != "LC_DYLD_ENVIRONMENT", "Embedded loader environment")
        if command.endswith("_DYLIB") or command in ("LC_LOAD_DYLINKER", "LC_RPATH"):
            match = re.search(r"(?m)^\s*(?:name|path) (.+) \(offset \d+\)$", block)
            require(match, f"Cannot read {command}")
            (search if command == "LC_RPATH" else libraries).append(match[1])
    require(any(name.endswith(".dylib") for name in libraries), "No macOS libraries found")
    return libraries, search


def elf_links(output, target):
    interpreter = re.findall(r"Requesting program interpreter: ([^\]]+)\]", output)
    needed = re.findall(r"\(NEEDED\).*?\[([^\]]+)\]", output)
    search = [path for value in re.findall(r"\(R(?:UN)?PATH\).*?\[([^\]]*)\]", output)
              for path in value.split(":")]
    loader = "ld-linux-aarch64.so.1" if target.startswith("aarch64-") else "ld-linux-x86-64.so.2"
    require(len(interpreter) == 1 and Path(interpreter[0]).name == loader and needed,
            "Expected a dynamically linked GNU/Linux executable")
    return interpreter + [name for name in needed if "/" in name], search, needed


def linux_libraries(output, needed):
    resolved = {}
    for row in output.splitlines():
        if row.strip().startswith(("linux-vdso.", "linux-gate.")):
            continue
        match = re.fullmatch(r"\s*(?:(\S+) => )?(/\S+) \(0x[0-9a-fA-F]+\)\s*", row)
        require(match, "Missing or unrecognized Linux library")
        resolved[match[1] or match[2]] = match[2]
    require(set(needed) <= resolved.keys(), "Incomplete Linux library resolution")
    return list(resolved.values())


def environment(root):
    env = {"PATH": f"{root}/tools/bin:/usr/bin:/bin", "LC_ALL": "C"}
    for key in ("HOME", "TMPDIR", "XDG_RUNTIME_DIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME",
                "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"):
        path = root / key.lower()
        path.mkdir(mode=0o700)
        env[key] = str(path)
    return env


def run(command, cwd, env, timeout=10):
    require(Path(command[0]).is_absolute(), "Supply absolute paths to trusted host programs")
    with subprocess.Popen(command, cwd=cwd, env=env, start_new_session=True,
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as process:
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except BaseException:
            # The editor can still have a server child when the deadline expires.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            raise
    if process.returncode:
        detail = stderr.decode(errors="replace")[-800:]
        raise ValueError(f"{Path(command[0]).name} exited {process.returncode}: {detail}")
    return stdout.decode().strip()


def links(binary, expected, execute, args):
    target, policy = expected["target"], expected["linkage"]
    if target.endswith("-darwin"):
        libraries, search = mac_links(execute(["/usr/bin/otool", "-l", binary]))
    else:
        libraries, search, needed = elf_links(execute([args.readelf, "-W", "-l", "-d", binary]), target)
        # ldd can run the program's loader. Check its path and search roots first.
        check_paths(libraries + search, target, policy)
        libraries += linux_libraries(execute([args.ldd, binary]), needed)
    store = check_paths(libraries + search, target, policy)
    return {"libraries": sorted(set(libraries)), "search": search, "storeDependent": store}


EDITOR = r"""
local root, server, identity = arg[1], arg[2], arg[3]
assert(vim.fn.has('nvim-0.11') == 1 and vim.fn.has('nvim-' .. arg[4]) == 1)
vim.opt.runtimepath = {root, assert(vim.env.VIMRUNTIME)}
vim.o.packpath = ''
assert(vim.fn.exepath('myr-lsp') == server)
for _, file in ipairs({'lsp/myr.lua', 'lua/myr/init.lua', 'syntax/myr.vim'}) do
  local paths = vim.api.nvim_get_runtime_file(file, true)
  assert(#paths == 1 and paths[1] == root .. '/' .. file, file)
end
vim.cmd('filetype plugin on')
vim.cmd('syntax enable')
local info, exit, signal
assert(vim.lsp.config.myr.cmd[1] == 'myr-lsp')
assert(require('myr').setup({
  cmd = {server, '--stdio'},
  on_init = function(_, result) info = result.serverInfo end,
  on_exit = function(code, sig) exit, signal = code, sig end,
}))
vim.cmd('edit sample.myr')
assert(vim.bo.filetype == 'myr' and vim.b.current_syntax == 'myr')
assert(vim.bo.commentstring == '// %s')
assert(vim.fn.synIDattr(vim.fn.synID(1, 1, 1), 'name') == 'myrDeclaration')
assert(vim.fn.synIDattr(vim.fn.synID(2, 14, 1), 'name') == 'myrReference')
assert(vim.wait(5000, function() return info ~= nil end, 20), 'stdio initialize')
assert(info.name == 'myr-lsp' and info.version == identity)
local client = assert(vim.lsp.get_clients({bufnr = 0, name = 'myr'})[1])
local reports = {}
for _, level in ipairs({'start', 'ok', 'info'}) do
  vim.health[level] = function(text) reports[text] = true end
end
vim.health.warn, vim.health.error = error, error
require('myr.health').check()
assert(reports['myr-lsp ' .. identity])
local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
vim.api.nvim_buf_set_lines(0, 0, -1, false, {'pane records {'})
assert(vim.wait(5000, function()
  return #vim.diagnostic.get(0, {severity = vim.diagnostic.severity.ERROR}) > 0
end, 20), 'missing syntax diagnostic')
vim.api.nvim_buf_set_lines(0, 0, -1, false, lines)
assert(vim.wait(5000, function() return #vim.diagnostic.get(0) == 0 end, 20), 'repair failed')
local symbols = client:request_sync('textDocument/documentSymbol', {
  textDocument = {uri = vim.uri_from_bufnr(0)},
}, 2000, 0)
assert(symbols and #symbols.result == 2, 'missing repaired pane or screen')
client:stop()
assert(vim.wait(5000, function() return exit ~= nil end, 20), 'stdio shutdown')
assert(exit == 0 and signal == 0)
vim.cmd('helptags ' .. vim.fn.fnameescape(root .. '/doc'))
vim.cmd('help myr-health')
assert(vim.api.nvim_buf_get_name(0) == root .. '/doc/myr.txt')
io.write('myr editor ok')
"""


def smoke(root, expected, args):
    work = root / "work"
    work.mkdir()
    env = environment(root)

    def execute(command, timeout=10):
        return run(command, work, env, timeout)

    if expected["target"] == "x86_64-apple-darwin":
        require(execute(["/usr/sbin/sysctl", "-in", "sysctl.proc_translated"]) in ("", "0"),
                "Run natively without Rosetta")
    binaries = [root / "tools" / file for file in BINARIES]
    config, server = binaries
    for binary in binaries:
        check_image(binary, expected["target"])
    native = {file.name: links(file, expected, execute, args) for file in binaries}

    identity = "{version} ({revision}; catalog {catalogVersion})".format(**expected)
    for binary in binaries:
        require(execute([binary, "--version"]) == f"{binary.name} {identity}",
                f"Unexpected {binary.name} identity")
        require(binary.name in execute([binary, "--help"]), f"Missing {binary.name} help")
    sample = work / "sample.myr"
    sample.write_text("pane records {title:'Records'}\nscreen Main [records]\n", encoding="utf-8")
    require(execute([config, "check", sample]).startswith("Valid syntax"), "CLI validation failed")
    probe = root / "editor.lua"
    probe.write_text(EDITOR, encoding="utf-8")
    result = execute([args.nvim, "--headless", "-u", "NONE", "-i", "NONE", "-n", "--noplugin",
                      "-l", probe, root / "neovim", server, identity, expected["neovimMinimum"]], timeout=30)
    require(result == "myr editor ok", "Incomplete Neovim check")
    return native


def verify(args):
    compiler = args.compiler_info.read_bytes()
    expected = expectations(args.expect.read_bytes(), compiler.decode())
    require(args.nvim.is_absolute(), "Supply an absolute path to the trusted Neovim executable")
    # Never use TMPDIR from an activated development shell or search the caller's PATH.
    with tempfile.TemporaryDirectory(prefix="myr-verify-", dir="/tmp") as temporary:
        root = Path(temporary).resolve()
        tools = unpack(args.tools, root / "tools", expected, "tools")
        runtime = unpack(args.neovim, root / "neovim", expected, "neovim")
        require(all(tools[name] == runtime[name] for name in LICENSES), "Project licenses differ")
        native = smoke(root, expected, args)
    return {"release": expected, "compilerInfoSha256": sha256(compiler),
            "files": {"tools": tools, "neovim": runtime},
            "native": native, "checks": ["archive", "provenance", "compiler record", "native",
                                        "cli", "stdio", "health", "syntax", "help"],
            "notices": "inventory verified"}


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--trusted-owner-build", action="store_true", required=True,
                        help="confirm both archives are trusted and may execute code")
    parser.add_argument("--tools", type=Path, required=True, help="tools .tar.gz with .sha256 sidecar")
    parser.add_argument("--neovim", type=Path, required=True, help="runtime .tar.gz with .sha256 sidecar")
    parser.add_argument("--expect", type=Path, required=True, help="independent release record (JSON)")
    parser.add_argument("--compiler-info", type=Path, required=True, help="build-time rustc -vV output")
    parser.add_argument("--nvim", type=Path, required=True, help="absolute path to trusted Neovim 0.11+")
    parser.add_argument("--readelf", type=Path, default=Path("/usr/bin/readelf"))
    parser.add_argument("--ldd", type=Path, default=Path("/usr/bin/ldd"))
    args = parser.parse_args()
    try:
        report = verify(args)
    except (ValueError, KeyError, TypeError, OSError, tarfile.TarError, EOFError,
            subprocess.TimeoutExpired) as error:
        parser.error(str(error))
    print(json.dumps(report, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
