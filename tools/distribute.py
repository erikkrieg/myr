"""Export editor distributions from a reviewed Myr commit."""
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import shutil
import re

ROOT = Path(__file__).resolve().parents[1]
SOURCE = "https://github.com/erikkrieg/myr"
PLUGIN_FILES = (
    "README.md", "ftdetect/myr.vim", "syntax/myr.vim",
    "lua/myr/init.lua", "lua/myr/health.lua", "lsp/myr.lua",
    "doc/myr.txt", "ftplugin/myr.lua",
)


def git(*args):
    return subprocess.check_output(["git", "-C", str(ROOT), *args])


def commit(revision):
    return git("rev-parse", "--verify", revision + "^{commit}").decode().strip()


def export_plugin(destination, revision):
    revision = commit(revision)
    destination.mkdir(parents=True, exist_ok=False)
    files = {}
    for name in PLUGIN_FILES:
        content = git("show", f"{revision}:editors/neovim/{name}")
        path = destination / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        files[name] = hashlib.sha256(content).hexdigest()
    (destination / "SOURCE.json").write_text(json.dumps({
        **identity(revision), "sha256": files,
    }, indent=2) + "\n")


def identity(revision):
    package = tomllib.loads(git("show", f"{revision}:Cargo.toml").decode())["workspace"]["package"]
    catalog = git("show", f"{revision}:crates/myr-language/src/catalog.rs").decode()
    version = re.search(r"^pub const VERSION: u32 = ([0-9]+);$", catalog, re.MULTILINE)
    if version is None:
        raise ValueError("Cannot determine the catalog version at the requested revision")
    return {"repository": SOURCE, "revision": revision, "version": package["version"],
            "catalogVersion": int(version[1]), "neovimMinimum": "0.11", "rustMinimum": package["rust-version"]}


def export_tools(destination, revision, server, config, target):
    revision = commit(revision)
    if not re.fullmatch(r"[a-z0-9_-]+", target):
        raise ValueError("Target must be a Rust target triple")
    metadata = identity(revision)
    expected = f'{metadata["version"]} ({revision}; catalog {metadata["catalogVersion"]})'
    for name, binary in [("myr-lsp", server), ("myr-config", config)]:
        version = subprocess.check_output([str(binary.resolve()), "--version"], timeout=3).decode().strip()
        if version != f"{name} {expected}":
            raise ValueError(f"{name} identity does not match the requested source revision: {version}")
    destination.mkdir(parents=True, exist_ok=False)
    (destination / "bin").mkdir()
    hashes = {}
    for name, binary in [("myr-lsp", server), ("myr-config", config)]:
        path = destination / "bin" / name
        shutil.copyfile(binary, path)
        path.chmod(0o755)
        hashes[f"bin/{name}"] = hashlib.sha256(path.read_bytes()).hexdigest()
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


def publish_plugin(repository, revision):
    metadata = json.loads(subprocess.check_output([
        "gh", "repo", "view", repository, "--json", "isPrivate,url",
    ]))
    if not metadata["isPrivate"]:
        raise ValueError("Myr's generated plugin must remain private")
    with tempfile.TemporaryDirectory(prefix="myr-plugin-") as temp:
        destination = Path(temp) / "export"
        export_plugin(destination, revision)
        checkout = Path(temp) / "checkout"
        subprocess.run(["git", "clone", "--quiet", metadata["url"], str(checkout)], check=True)
        tracked = subprocess.check_output(["git", "-C", str(checkout), "ls-files", "-z"])
        if tracked:
            provenance = checkout / "SOURCE.json"
            if not provenance.exists() or json.loads(provenance.read_text()).get("repository") != SOURCE:
                raise ValueError("Refusing to replace a repository not generated from Myr")
        subprocess.run(["git", "-C", str(checkout), "rm", "-r", "--ignore-unmatch", "."], check=True, stdout=subprocess.DEVNULL)
        import shutil
        shutil.copytree(destination, checkout, dirs_exist_ok=True)
        subprocess.run(["git", "-C", str(checkout), "add", "."], check=True)
        changed = subprocess.run(["git", "-C", str(checkout), "diff", "--cached", "--quiet"]).returncode
        if changed == 0:
            print("Plugin distribution is already current")
            return
        if changed != 1:
            raise RuntimeError("Could not inspect generated plugin changes")
        source_revision = json.loads((destination / "SOURCE.json").read_text())["revision"]
        subprocess.run(["git", "-C", str(checkout), "commit", "-m", f"Generate Neovim runtime from Myr {source_revision[:12]}"], check=True)
        subprocess.run(["git", "-C", str(checkout), "push", "origin", "HEAD:main"], check=True)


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
    publish = commands.add_parser("publish-neovim")
    publish.add_argument("--repository", default="erikkrieg/myr.nvim")
    publish.add_argument("--revision", default="HEAD")
    args = parser.parse_args()
    if args.command == "publish-neovim":
        publish_plugin(args.repository, args.revision)
    elif args.command == "tools":
        export_tools(args.destination, args.revision, args.server, args.config, args.target)
        print(archive(args.destination) if args.archive else args.destination)
    else:
        export_plugin(args.destination, args.revision)
        print(archive(args.destination) if args.archive else args.destination)


if __name__ == "__main__":
    main()
