"""Check Myr feature sets serially, or run a standalone consumer."""

import argparse
from itertools import combinations
import json
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
FEATURES = ("derive", "json5", "kitty", "layout-config", "period-picker")


def matrix_commands():
    # Unqualified test targets include integration tests and doctests.
    test = ["cargo", "test", "--locked", "-p", "myr", "--no-fail-fast"]
    yield test
    yield [*test, "--no-default-features"]
    check = ["cargo", "check", "--locked", "-p", "myr", "--all-targets"]
    for size in range(1, len(FEATURES) + 1):
        for enabled in combinations(FEATURES, size):
            yield [*check, "--no-default-features", "--features", ",".join(enabled)]
    # Exercise each drawing layer without a backend and the compressed transport alone.
    for features in ("draw-2d", "draw-3d", "kitty-zlib", "draw-3d,kitty-zlib"):
        yield [*check, "--no-default-features", "--features", features]
    yield [*check, "--all-features"]


def run(command, cwd):
    print(f"+ {shlex.join(command)}", flush=True)
    subprocess.run(command, cwd=cwd, check=True)


def matrix():
    failures = []
    for command in matrix_commands():
        try:
            run(command, ROOT)
        except subprocess.CalledProcessError:
            failures.append(shlex.join(command))
    if failures:
        raise SystemExit("Failed feature checks:\n" + "\n".join(failures))


def consumer(*, macros=False):
    with tempfile.TemporaryDirectory(prefix="myr-consumer-") as directory:
        app = Path(directory)
        (app / "src").mkdir()
        source = "macro_consumer.rs" if macros else "consumer.rs"
        shutil.copyfile(ROOT / "tools" / source, app / "src/main.rs")
        dependency = json.dumps(str(ROOT / "crates/myr"), ensure_ascii=False)
        entry = f'myr = {{ path = {dependency} }}'
        if macros:
            entry = f'ui = {{ package = "myr", path = {dependency}, features = ["derive"] }}'
        (app / "Cargo.toml").write_text(f"""[workspace]

[package]
name = "myr-consumer"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
{entry}
""", encoding="utf-8")
        # Resolve only the disposable lock to add the consumer and prune workspace packages.
        shutil.copyfile(ROOT / "Cargo.lock", app / "Cargo.lock")
        run(["cargo", "tree", "--offline", "--depth", "1"], app)
        run(["cargo", "run", "--offline", "--locked", "--jobs", "2"], app)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("check", choices=["matrix", "consumer", "macro-consumer"])
    check = parser.parse_args().check
    if check == "matrix":
        matrix()
    else:
        consumer(macros=check == "macro-consumer")
