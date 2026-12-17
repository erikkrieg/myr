"""Run the framework's terminal journeys against the current build."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from test_support.gate import run_driver

DRIVERS = ROOT / "crates/myr/tests"
EXAMPLES = ("playground", "background", "shared-data", "flow", "kitty", "layout", "directory")


def pointer_executable():
    cargo = subprocess.run([
        "cargo", "test", "--locked", "-p", "myr", "--all-features",
        "--test", "interaction", "--no-run", "--message-format=json",
    ], check=True, cwd=ROOT, stdout=subprocess.PIPE, text=True)
    paths = [message["executable"] for message in map(json.loads, cargo.stdout.splitlines())
             if message.get("executable") and message["target"]["name"] == "interaction"]
    if len(paths) != 1:
        raise SystemExit(f"Expected one interaction executable, found {len(paths)}")
    return Path(paths[0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--examples", type=Path, default=Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")) / "debug/examples")
    parser.add_argument("--pointer", type=Path, help="Reuse Cargo's interaction executable")
    parser.add_argument("--only", action="append", choices=("pointer", *EXAMPLES, "themes"))
    args = parser.parse_args()
    if not __debug__:
        parser.error("Enable Python assertions for the terminal tests")
    for case in args.only or ("pointer", *EXAMPLES, "themes"):
        driver = DRIVERS / (case.replace("-", "_") + "_pty.py")
        if case == "pointer":
            command = [(args.pointer or pointer_executable()).resolve()]
        elif case == "themes":
            command = ["--binary-dir", args.examples.resolve()]
        else:
            command = [args.examples.resolve() / case]
        run_driver([driver, *command])


if __name__ == "__main__":
    main()
