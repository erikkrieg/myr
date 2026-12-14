"""Export editor distributions from a reviewed Myr commit."""
import argparse
import base64
import difflib
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tomllib
import re
import sys

if sys.flags.isolated:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
from notices import notice_files

ROOT = Path(__file__).resolve().parents[1]
SOURCE = "https://github.com/erikkrieg/myr"
MIRROR = "erikkrieg/myr.nvim"
MIRROR_URL = f"https://github.com/{MIRROR}"
MIRROR_REF = "refs/heads/main"
LICENSES = ("LICENSE-MIT", "LICENSE-APACHE")
PLUGIN_FILES = (
    *LICENSES,
    "README.md", "ftdetect/myr.vim", "syntax/myr.vim",
    "lua/myr/init.lua", "lua/myr/health.lua", "lsp/myr.lua",
    "doc/myr.txt", "ftplugin/myr.lua",
)


def git(*args, directory=None):
    # A partial clone must fail offline rather than fetch an object during review.
    env = dict(os.environ, GIT_ALLOW_PROTOCOL="", GIT_NO_LAZY_FETCH="1", GIT_NO_REPLACE_OBJECTS="1")
    return subprocess.check_output(["git", "-C", str(directory or ROOT), *args], env=env)


def commit(revision):
    return git("rev-parse", "--verify", "--end-of-options", revision + "^{commit}").decode().strip()


def plugin_source(name):
    return name if name in LICENSES else f"editors/neovim/{name}"


def runtime_files(revision):
    files = {name: git("cat-file", "blob", f"{revision}:{plugin_source(name)}") for name in PLUGIN_FILES}
    hashes = {name: hashlib.sha256(content).hexdigest() for name, content in files.items()}
    manifest = json.dumps({**identity(revision), "sha256": hashes}, indent=2) + "\n"
    return {**files, "SOURCE.json": manifest.encode()}


def export_plugin(destination, revision):
    revision = commit(revision)
    files = runtime_files(revision)
    destination.mkdir(parents=True, exist_ok=False)
    for name, content in files.items():
        path = destination / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)


def identity(revision):
    package = tomllib.loads(git("show", f"{revision}:Cargo.toml").decode())["workspace"]["package"]
    catalog = git("show", f"{revision}:crates/myr-language/src/catalog.rs").decode()
    version = re.search(r"^pub const VERSION: u32 = ([0-9]+);$", catalog, re.MULTILINE)
    if version is None:
        raise ValueError("Cannot determine the catalog version at the requested revision")
    return {"repository": SOURCE, "revision": revision, "version": package["version"],
            "catalogVersion": int(version[1]), "neovimMinimum": "0.11", "rustMinimum": package["rust-version"]}


def dependency_notices(revision, target):
    inputs = ("Cargo.lock", "Cargo.toml", "crates", "LICENSE-MIT", "LICENSE-APACHE")
    if commit("HEAD") != revision or git("status", "--porcelain", "--", *inputs):
        raise ValueError("Export tools from a clean checkout at the requested revision")
    graph = subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--filter-platform", target,
    ], cwd=ROOT)
    return notice_files(json.loads(graph))


def export_tools(destination, revision, server, config, target):
    revision = commit(revision)
    if not re.fullmatch(r"[a-z0-9_-]+", target):
        raise ValueError("Target must be a Rust target triple")
    metadata = identity(revision)
    expected = f'{metadata["version"]} ({revision}; catalog {metadata["catalogVersion"]})'
    local = [ROOT, Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]
    prefixes = {os.fsencode(p) + b"/" for path in local for p in (path.absolute(), path.resolve())}
    binaries = {}
    for name, binary in [("myr-lsp", server), ("myr-config", config)]:
        data = binary.read_bytes()
        if any(prefix in data for prefix in prefixes):
            raise ValueError(f"{name} embeds a local path. Rebuild with --remap-path-prefix")
        binaries[name] = data
        version = subprocess.check_output([str(binary.resolve()), "--version"], timeout=3).decode().strip()
        if version != f"{name} {expected}":
            raise ValueError(f"{name} identity does not match the requested source revision: {version}")
    notices = dependency_notices(revision, target)
    destination.mkdir(parents=True, exist_ok=False)
    (destination / "bin").mkdir()
    hashes = {}
    for name, data in notices.items():
        path = destination / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        hashes[name] = hashlib.sha256(data).hexdigest()
    for name in (*LICENSES, "crates/myr-layout/licenses/Catppuccin.txt",
                 "crates/myr-layout/licenses/Dracula.txt"):
        path = destination / (name if name in LICENSES else f"licenses/{Path(name).name}")
        path.parent.mkdir(parents=True, exist_ok=True)
        data = git("cat-file", "blob", f"{revision}:{name}")
        path.write_bytes(data)
        hashes[path.relative_to(destination).as_posix()] = hashlib.sha256(data).hexdigest()
    for name, data in binaries.items():
        path = destination / "bin" / name
        path.write_bytes(data)
        path.chmod(0o755)
        hashes[f"bin/{name}"] = hashlib.sha256(data).hexdigest()
    (destination / "SOURCE.json").write_text(json.dumps({**metadata,"target":target,"sha256":hashes}, indent=2)+"\n")


def archive(directory):
    output = directory.with_suffix(directory.suffix + ".tar.gz")
    with output.open("xb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", filename="", mtime=0) as compressed:
        with tarfile.open(fileobj=compressed, mode="w") as tar:
            for path in sorted(directory.rglob("*")):
                if not path.is_file():
                    continue
                data = path.read_bytes()
                info = tarfile.TarInfo(str(Path(directory.name) / path.relative_to(directory)))
                info.size = len(data)
                info.mode = 0o755 if path.stat().st_mode & 0o111 else 0o644
                tar.addfile(info, io.BytesIO(data))
    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    output.with_suffix(output.suffix + ".sha256").write_text(f"{digest}  {output.name}\n")
    return output


def verified_mirror(directory, head):
    paths = {*PLUGIN_FILES, "SOURCE.json"}
    expected = {name: b"100644 blob" for name in paths}
    for name in paths:
        for parent in Path(name).parents[:-1]:
            expected[str(parent)] = b"040000 tree"

    entries = git("ls-tree", "-rz", "-t", "--full-tree", head, directory=directory)
    blobs = {}
    for entry in entries.rstrip(b"\0").split(b"\0"):
        header, _, path = entry.partition(b"\t")
        kind, _, oid = header.rpartition(b" ")
        name = path.decode()
        if expected.pop(name, None) != kind:
            raise ValueError("Unexpected mirror path or file type")
        if name in paths:
            blobs[name] = oid.decode()
    if expected:
        raise ValueError("Missing mirror files")

    manifest_bytes = git("cat-file", "blob", blobs["SOURCE.json"], directory=directory)
    manifest = json.loads(manifest_bytes)
    if not isinstance(manifest, dict) or manifest.get("repository") != SOURCE:
        raise ValueError("Invalid mirror provenance")
    previous = manifest.get("revision")
    if not isinstance(previous, str) or not re.fullmatch("[0-9a-f]{40}(?:[0-9a-f]{24})?", previous):
        raise ValueError("Expected a full source commit in SOURCE.json")
    # Regenerate even the manifest. A hand-edited file and its updated hash must fail together.
    files = runtime_files(commit(previous))
    if files["SOURCE.json"] != manifest_bytes:
        raise ValueError("Mirror manifest differs from its recorded source")
    for name in PLUGIN_FILES:
        if git("cat-file", "blob", blobs[name], directory=directory) != files[name]:
            raise ValueError(f"Mirror differs from its recorded source: {name}")
    return files


def github(query, **variables):
    request = json.dumps({"query": query, "variables": variables}).encode()
    result = json.loads(subprocess.check_output([
        "gh", "api", "--hostname", "github.com", "--method", "POST", "graphql", "--input", "-",
    ], input=request))
    if result.get("errors"):
        raise ValueError("GitHub rejected the mirror request")
    return result["data"]


def update_private_mirror(head, revision, changes):
    owner, name = MIRROR.split("/")
    metadata = github("""
        query($owner: String!, $name: String!, $ref: String!) {
          repository(owner: $owner, name: $name) {
            isPrivate visibility url ref(qualifiedName: $ref) { id target { oid } }
          }
        }
    """, owner=owner, name=name, ref=MIRROR_REF)["repository"]
    if not metadata or metadata.get("url") != MIRROR_URL:
        raise ValueError("Unexpected mirror destination")
    if metadata.get("isPrivate") is not True or metadata.get("visibility") != "PRIVATE":
        raise ValueError("Expected the private Myr plugin repository")
    branch = metadata["ref"]
    if not branch or branch["target"]["oid"] != head:
        raise ValueError("Mirror main has changed. Review a fresh snapshot")

    # The server checks the exact parent again when committing, including races after the query.
    result = github("""
        mutation($input: CreateCommitOnBranchInput!) {
          createCommitOnBranch(input: $input) { commit { oid } }
        }
    """, input={
        "branch": {"id": branch["id"]},
        "expectedHeadOid": head,
        "message": {"headline": f"build(neovim): export runtime from Myr {revision[:12]}"},
        "fileChanges": {"additions": [
            {"path": name, "contents": base64.b64encode(content).decode()}
            for name, content in changes.items()
        ]},
    })
    print("Updated private mirror:", result["createCommitOnBranch"]["commit"]["oid"])


def show_changes(before, changes):
    for name, content in changes.items():
        diff = difflib.unified_diff(
            before[name].decode().splitlines(keepends=True),
            content.decode().splitlines(keepends=True),
            f"a/{name}", f"b/{name}",
        )
        for line in diff:
            print(line, end="" if line.endswith("\n") else "\n\\ No newline at end of file\n")


def publish_plugin(repository, revision, mirror, approval=None):
    if repository != MIRROR:
        raise ValueError(f"Only {MIRROR} is allowed")
    head = git("rev-parse", "--verify", MIRROR_REF + "^{commit}", directory=mirror).decode().strip()
    before = verified_mirror(mirror, head)
    revision = commit(revision)
    after = runtime_files(revision)
    changes = {name: content for name, content in after.items() if before[name] != content}
    if not changes:
        print("Local mirror snapshot is already current")
        return

    manifest_hash = hashlib.sha256(after["SOURCE.json"]).hexdigest()
    plan = [MIRROR_URL, MIRROR_REF, head, revision, manifest_hash]
    token = hashlib.sha256(json.dumps(plan).encode()).hexdigest()
    if approval is None:
        print(f"Dry run: {MIRROR_URL} {MIRROR_REF} at {head} from Myr {revision}")
        show_changes(before, changes)
        print(f"Approval for this update: {token}")
        return
    if approval != token:
        raise ValueError("Approval does not match this update. Repeat the local dry run")
    update_private_mirror(head, revision, changes)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    plugin = commands.add_parser("neovim")
    plugin.add_argument("destination", type=Path)
    plugin.add_argument("--revision", default="HEAD")
    plugin.add_argument("--archive", action="store_true")
    binaries = commands.add_parser("tools")
    binaries.add_argument("destination", type=Path)
    binaries.add_argument("--revision", default="HEAD")
    binaries.add_argument("--server", type=Path, required=True)
    binaries.add_argument("--config", type=Path, required=True)
    binaries.add_argument("--target", required=True)
    binaries.add_argument("--archive", action="store_true")
    publish = commands.add_parser("publish-neovim", allow_abbrev=False)
    publish.add_argument("--repository", default=MIRROR, choices=[MIRROR])
    publish.add_argument("--mirror", type=Path, required=True, help="local mirror snapshot with main")
    publish.add_argument("--revision", default="HEAD")
    mode = publish.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="show a local diff only (default)")
    mode.add_argument("--approve", metavar="TOKEN", help="apply the exact reviewed update")
    args = parser.parse_args()
    if args.command == "publish-neovim":
        try:
            publish_plugin(args.repository, args.revision, args.mirror, args.approve)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            parser.error(str(error))
    elif args.command == "tools":
        try:
            export_tools(args.destination, args.revision, args.server, args.config, args.target)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            parser.error(str(error))
        print(archive(args.destination) if args.archive else args.destination)
    else:
        export_plugin(args.destination, args.revision)
        print(archive(args.destination) if args.archive else args.destination)


if __name__ == "__main__":
    main()
