"""Bounded synthetic measurements. Run after one explicit build; never builds implicitly."""
import argparse
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from test_support.terminal import Session


def cpu_seconds(value):
    parts = value.split(":")
    return sum(float(part) * 60 ** index for index, part in enumerate(reversed(parts)))


def process_sample(pid):
    row = subprocess.check_output(["ps", "-p", str(pid), "-o", "time=,rss="], text=True).split()
    return cpu_seconds(row[0]), int(row[1])


def interactive(binary):
    with tempfile.TemporaryDirectory(prefix="myr-measure-") as directory:
        path = Path(directory) / "ui.myr"
        path.write_text("")
        ui = Session(binary, 120, ("--user-config",str(path)))
        try:
            ui.wait("Sample 001")
            children = subprocess.check_output(["pgrep", "-P", str(ui.process.pid)],text=True).split()
            if len(children)!=1:
                raise RuntimeError("Expected one app child in the task-owned terminal supervisor")
            pid = int(children[0])
            ui.settle()
            before_cpu, rss = process_sample(pid)
            before_bytes = len(ui.raw)
            started = time.monotonic()
            while time.monotonic()-started < 2:
                ui.pump(0.05)
            after_cpu, after_rss = process_sample(pid)
            idle_wall = time.monotonic()-started
            idle_bytes = len(ui.raw)-before_bytes
            reloads = []
            for number in range(3):
                temporary = path.with_suffix(".next")
                temporary.write_text(f"screen Overview {{title:'Measured {number}'}}")
                started = time.monotonic()
                os.replace(temporary,path)
                ui.wait(f"Layout playground / Measured {number}")
                reloads.append((time.monotonic()-started)*1000)
            ui.quit()
            return {"idle_wall_seconds":idle_wall,"idle_cpu_seconds":after_cpu-before_cpu,
                    "idle_output_bytes":idle_bytes,"rss_kib":max(rss,after_rss),
                    "reload_ms":reloads,"note":"ps CPU resolution is 0.01 seconds; reload includes watcher debounce and terminal draw"}
        finally:
            ui.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries",type=Path,default=ROOT/"target/debug/examples")
    args = parser.parse_args()
    binaries = args.binaries.resolve()
    result = {"host":platform.system(),"machine":platform.machine(),
              "core":json.loads(subprocess.check_output([binaries/"measure"],timeout=30)),
              "terminal":interactive(binaries/"layout")}
    print(json.dumps(result,indent=2))


if __name__=="__main__":
    main()
