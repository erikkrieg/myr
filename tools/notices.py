"""Bundle source notices from trusted, local Cargo metadata (format version 1).

Run cargo metadata --format-version 1 --locked --offline with the build's
features. Supply its JSON on stdin or with --metadata. Use the unfiltered
graph for a cross-platform superset, or Cargo's --filter-platform for a
target-specific graph. Cargo can unify features across workspace members.
The result describes resolved sources, not linker inputs or system libraries.

The distributor supplies the workspace's own licenses and palette notices.
Review the collected texts and source availability before release. Retain
every supplied notice. Record any MIT alternative used in the inventory.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import tempfile


DEFAULT_PACKAGES = ("myr-lsp", "myr-language")
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
MYR_GIT = re.compile(
    r"git\+https://github\.com/erikkrieg/myr(?:\.git)?"
    r"(?:\?branch=main|\?rev=[0-9a-f]{7,40})?#[0-9a-f]{40}"
)
MYR_PATHS = {
    "myr": "crates/myr",
    "myr-layout": "crates/myr-layout",
    "myr-language": "crates/myr-language",
    "myr-macros": "crates/myr-macros",
    "myr-neovim": "editors/neovim",
    "myr-period": "crates/myr-period",
}


def index_by_id(records):
    result = {}
    for record in records:
        key = record["id"]
        if not isinstance(key, str) or not key or key in result:
            raise ValueError("Missing or duplicate Cargo package ID")
        result[key] = record
    return result


def dependencies(node):
    edges = set()
    if "dependencies" in node and set(node["dependencies"]) != {d["pkg"] for d in node["deps"]}:
        raise ValueError("Inconsistent Cargo dependency lists")
    for dep in node["deps"]:
        if not dep["dep_kinds"]:
            raise ValueError("Missing dependency kinds in Cargo resolve graph")
        for entry in dep["dep_kinds"]:
            kind = entry["kind"]
            if kind not in (None, "build", "dev"):
                raise ValueError("Unknown Cargo dependency kind")
            if kind != "dev":
                edges.add(dep["pkg"])
    return edges


def closure(metadata, roots):
    if metadata["version"] != 1 or not metadata.get("resolve"):
        raise ValueError("Expected resolved Cargo metadata version 1 without --no-deps")
    packages = index_by_id(metadata["packages"])
    nodes = index_by_id(metadata["resolve"]["nodes"])
    members = set(metadata["workspace_members"])
    pending = []
    for name in roots:
        matches = [key for key in members if packages[key]["name"] == name]
        if len(matches) != 1:
            raise ValueError(f"Expected one workspace package named {name}")
        pending.extend(matches)

    graph = {}
    while pending:
        key = pending.pop()
        if key in graph:
            continue
        if key not in nodes or key not in packages:
            raise ValueError("Incomplete Cargo resolve graph")
        node = nodes[key]
        edges = dependencies(node)
        graph[key] = (packages[key], key in members, sorted(node["features"]), edges)
        pending.extend(edges)
    return graph


def component(package):
    name, version = package["name"], package["version"]
    if not re.fullmatch(r"[A-Za-z0-9_-]+", name) or not re.fullmatch(
        r"\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?", version, re.ASCII
    ) or version.endswith("."):
        raise ValueError("Unsafe package name or version")
    return f"{name}-{version}"


# Match the entire declaration, including alternatives and exceptions. Markers
# only catch missing or stub texts. They never supply a missing declaration.
MIT_ALTERNATIVES = {
    "MIT OR Apache-2.0", "Apache-2.0 OR MIT",
    "MIT/Apache-2.0", "Apache-2.0/MIT", "Unlicense OR MIT",
}
DECLARATIONS = MIT_ALTERNATIVES | {
    "MIT", "Apache-2.0", "MPL-2.0",
    "(MIT OR Apache-2.0) AND Unicode-3.0", "Apache-2.0 OR BSL-1.0",
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
    "BSD-3-Clause OR Apache-2.0", "0BSD OR MIT OR Apache-2.0",
    "Zlib", "Zlib OR Apache-2.0 OR MIT", "MIT OR Apache-2.0 OR Zlib",
    "MIT OR Zlib OR Apache-2.0",
}

# Match the complete case- and whitespace-normalized MIT grant through
# disclaimer, or MPL 2.0 through Exhibit B. Export the original bytes.
MIT_BODY_SHA256 = "56959050891f7b737ac4e803051170c7197f02df73d80bd9a78d968e305bf558"
MPL_SHA256 = "da4c44c6f085e773c147576dd132ed4985b336dca115e13d73555d0aaef1f87b"
IDENT_CASE_NOTICE_SHA256 = "d929e0be94b1f678f280e580b0c9abad1725c002cc9d7f991bafe64b5d80980f"

MARKERS = {
    "MIT": ("permission is hereby granted", "software is provided"),
    "Apache-2.0": ("apache license", "version 2.0", "end of terms and conditions"),
    "Unicode-3.0": ("unicode license v3", "permission is hereby granted", "data files"),
    "Unlicense": ("free and unencumbered software", "public domain"),
    "BSL-1.0": ("boost software license", "version 1.0"),
    "LLVM-exception": ("llvm exceptions", "embedded"),
    "BSD-3-Clause": ("redistribution and use", "neither the name"),
    "0BSD": ("permission to use, copy, modify", "with or without fee"),
    "Zlib": ("provided 'as-is'", "origin of this software"),
}


LICENSE = r"(?:licen[cs]es?|unlicen[cs]e|copying)"
NOTICE = rf"(?:{LICENSE}|copyrights?|notices?|authors|third[-_]party)"
LABEL = (r"(?:mit|mpl(?:-2\.0)?|apache(?:[-.]?2(?:\.0)?)?|apache-2\.0_with_llvm-exception|"
         r"unicode(?:-3\.0)?|unlicense|llvm|bsd(?:-3-clause)?|0bsd|boost|bsl-1\.0|zlib)")
EXTENSION = r"(?:\.(?:txt|md|rst))?"
TEXT_NAME = re.compile(
    rf"{NOTICE}(?:[-_.](?:{LABEL}|third[-_]party|notice|licenses))?{EXTENSION}",
    re.I | re.ASCII,
)
IN_DIRECTORY = re.compile(rf"{LABEL}{EXTENSION}", re.I | re.ASCII)
TERMS_NAME = re.compile(rf"(?:{LICENSE}(?:[-_.]{LABEL})?|{LABEL}){EXTENSION}", re.I | re.ASCII)
DIRECTORIES = {"licenses", "licences", "notices", "legal"}
PALETTES = {"licenses/Catppuccin.txt", "licenses/Dracula.txt"}


def read_text(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 1024 * 1024:
        raise ValueError(f"Expected a regular notice file up to 1 MiB: {path.name}")
    data = path.read_bytes()
    text = data.decode("utf-8-sig")
    if not text.strip() or re.search(r"[\x00-\x08\x0b\x0e-\x1f\x7f]", text):
        raise ValueError(f"Empty or non-text notice: {path.name}")
    return data


def gather(root, palettes=False):
    texts = {}
    for path in sorted(root.iterdir()):
        if path.name.lower() in DIRECTORIES and path.is_dir():
            if path.is_symlink():
                raise ValueError("Symlinked notice directory")
            for child in sorted(path.iterdir()):
                name = child.relative_to(root).as_posix()
                if not (TEXT_NAME.fullmatch(child.name) or IN_DIRECTORY.fullmatch(child.name)
                        or (palettes and name in PALETTES)):
                    raise ValueError(f"Unrecognized file in notice directory: {name}")
                texts[name] = read_text(child)
        elif TEXT_NAME.fullmatch(path.name):
            texts[path.name] = read_text(path)
        elif re.match(NOTICE, path.name, re.I | re.ASCII):
            raise ValueError(f"Unrecognized notice filename: {path.name}")
    if palettes and not PALETTES.issubset(texts):
        raise ValueError("Missing Myr palette notices")
    return texts


def complete_mit(text):
    prefix, grant, rest = text.partition("permission is hereby granted")
    return (re.fullmatch(r"(?:mit license )?(?:copyright .+ )?", prefix) is not None
            and sha256((grant + rest).encode()) == MIT_BODY_SHA256)


def check_terms(declaration, texts, *, registry=False):
    """Return the MIT evidence path only when relying on the registry alternative."""
    terms = {
        name: " ".join(data.decode("utf-8-sig").lower().split())
        for name, data in texts.items()
        if TERMS_NAME.fullmatch(Path(name).name)
    }
    if declaration == "MPL-2.0":
        if not any(sha256(text.encode()) == MPL_SHA256 for text in terms.values()):
            raise ValueError("Missing or unrecognized license text for MPL-2.0")
        return
    required = set(re.split(r"\s+(?:OR|AND|WITH)\s+|/", declaration.replace("(", "").replace(")", "")))
    missing = [term for term in sorted(required)
               if not any(all(part in text for part in MARKERS[term]) for text in terms.values())]
    if missing and registry and declaration in MIT_ALTERNATIVES:
        for name, text in terms.items():
            if complete_mit(text):
                return name
    if missing:
        raise ValueError("Missing or unrecognized license text for " + ", ".join(missing))


def ident_case_notice(root):
    # The crate's LICENSE omits the attribution. Copy only the reviewed comment.
    src = root / "src"
    if src.is_symlink():
        raise ValueError("Symlinked source notice directory")
    header = re.search(rb"(?m)^// Copyright [^\n]*\n(?://[^\n]*\n)*", read_text(src / "lib.rs"))
    if not header or sha256(header[0]) != IDENT_CASE_NOTICE_SHA256:
        raise ValueError("Missing or changed ident_case source notice")
    return header[0]


def source_notices(package, member, workspace):
    manifest = Path(package["manifest_path"])
    root = manifest.parent
    if (not manifest.is_absolute() or ".." in manifest.parts or manifest.name != "Cargo.toml"
            or root.is_symlink() or manifest.is_symlink() or not manifest.is_file()):
        raise ValueError("Invalid source manifest")
    source = package["source"]
    if package["license"] == "MPL-2.0" and source != REGISTRY:
        raise ValueError("MPL-2.0 reviewed for registry sources only")
    if member:
        if source is not None or not root.is_relative_to(workspace):
            raise ValueError("Expected a workspace path package")
        if package.get("license_file") is not None:
            raise ValueError("Review workspace license_file alongside the project licenses")
        return {}, None

    if source == REGISTRY:
        texts = gather(root)
    elif source and MYR_GIT.fullmatch(source):
        crate = MYR_PATHS.get(package["name"])
        checkout = root.parent.parent
        if not crate or root != checkout / crate or root.parent.is_symlink() or checkout.is_symlink():
            raise ValueError("Unexpected pinned Myr crate location")
        texts = gather(root, palettes=package["name"] == "myr-layout")
        for name, data in gather(checkout).items():
            texts[f"framework/{name}"] = data
    else:
        raise ValueError("Unreviewed source (expected crates.io or pinned Myr)")

    if package.get("license_file") is not None:
        declared = root / package["license_file"]
        if not declared.is_relative_to(root) or declared.relative_to(root).as_posix() not in texts:
            raise ValueError("Declared license_file is missing or outside the notice allowlist")
    mit_file = check_terms(package["license"], texts, registry=source == REGISTRY)
    if source == REGISTRY and (package["name"], package["version"]) == ("ident_case", "1.0.1"):
        texts["SOURCE-NOTICE.txt"] = ident_case_notice(root)
    return texts, mit_file


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def notice_files(metadata, packages=DEFAULT_PACKAGES):
    """Return archive-relative paths and bytes. Validate every source before writing."""
    roots = sorted(set(packages))
    if not roots:
        raise ValueError("Select at least one binary package")
    try:
        graph = closure(metadata, roots)
        workspace = Path(metadata["workspace_root"])
        labels = {key: component(entry[0]) for key, entry in graph.items()}
    except (KeyError, TypeError) as error:
        raise ValueError("Incomplete Cargo metadata (expected format version 1)") from error
    if len(set(label.lower() for label in labels.values())) != len(graph):
        raise ValueError("Ambiguous package name and version")

    inventory = {
        "format": 1,
        "roots": roots,
        "scope": "Resolved normal and build dependencies, including workspace packages",
        "packages": [],
    }
    files = {}
    errors = []
    for key in sorted(graph, key=labels.get):
        package, member, features, edges = graph[key]
        label = labels[key]
        declaration = package.get("license")
        try:
            if declaration not in DECLARATIONS:
                raise ValueError(f"Missing or unreviewed license declaration: {declaration!r}")
            texts, mit_file = source_notices(package, member, workspace)
            if len({name.lower() for name in texts}) != len(texts):
                raise ValueError("Case-insensitive notice path collision")
        except (ValueError, KeyError, TypeError, OSError) as error:
            errors.append(f"{label}: {error}")
            continue
        hashes = {}
        for name, data in texts.items():
            path = f"THIRD-PARTY/{label}/{name}"
            files[path] = data
            hashes[path] = sha256(data)
        entry = {
            "name": package["name"], "version": package["version"],
            "source": "workspace" if member else package["source"],
            "license": declaration, "features": features,
            "dependencies": sorted(labels[dep] for dep in edges),
            "sha256": hashes,
        }
        if mit_file:
            entry["selected_license"] = "MIT"
            entry["selected_license_file"] = f"THIRD-PARTY/{label}/{mit_file}"
        inventory["packages"].append(entry)
    if errors:
        raise ValueError("Review required before bundling:\n" + "\n".join(errors))
    document = json.dumps(inventory, sort_keys=True, indent=2) + "\n"
    files["THIRD-PARTY/inventory.json"] = document.encode()
    return files


def export_notices(destination, metadata, packages=DEFAULT_PACKAGES):
    """Create a fresh THIRD-PARTY subtree and return hashes for SOURCE.json."""
    files = notice_files(metadata, packages)
    target = destination / "THIRD-PARTY"
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination) as staging:
        for name, data in files.items():
            path = Path(staging) / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        if target.is_symlink() or target.exists():
            raise FileExistsError("THIRD-PARTY already exists")
        (Path(staging) / "THIRD-PARTY").rename(target)
    return {name: sha256(data) for name, data in files.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("destination", type=Path, help="distribution root for a new THIRD-PARTY tree")
    parser.add_argument("--metadata", type=Path, help="local Cargo metadata JSON (default: stdin)")
    parser.add_argument("-p", "--package", action="append",
                        help="workspace package, repeat to replace the Myr tool defaults")
    args = parser.parse_args()
    try:
        data = args.metadata.read_bytes() if args.metadata else sys.stdin.buffer.read()
        export_notices(args.destination, json.loads(data), args.package or DEFAULT_PACKAGES)
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
