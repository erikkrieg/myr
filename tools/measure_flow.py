"""Measure an already built release Flow example. Emit JSON without timing gates.

    cargo build --release --locked -p myr --features layout-config --example flow
    python3 -B tools/measure_flow.py "${CARGO_TARGET_DIR:-target}/release/examples/flow"

Repeat with the same binary on an idle host. Compare distributions across runs.
Each sample starts with a fresh widget and TestBackend. First and warm draws
include geometry, paint and terminal diffing at 120x34. Resize uses 80x24.
The PTY includes supervisor startup, real input, output transport and pyte.
Use --pairs 500 for a longer session. RSS samples are process snapshots.
For isolated geometry timings and retained vector capacities, run separately:

    cargo test --locked --release -p myr --lib flow::tests::measure_expanded_geometry -- --exact --ignored --nocapture
"""
import argparse
import fcntl
import json
import math
from pathlib import Path
import platform
import re
import statistics
import struct
import subprocess
import sys
import termios
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from test_support.gate import executable, identify
from test_support.terminal import Session


def distribution(samples):
    ordered = sorted(samples)
    return dict(median=statistics.median(ordered), p95=ordered[math.ceil(len(ordered) * .95) - 1],
                samples=samples)


def frame(ui, start, offset, plot):
    # Measure through the runner's synchronized draw, including transport and decoding.
    while ui.raw.find(b"\x1b[?2026l", offset) == -1:
        ui.pump()
        if ui.process.poll() is not None:
            raise RuntimeError("Flow exited before painting")
    elapsed = time.perf_counter_ns() - start
    for row, line in enumerate(ui.screen.display):
        match = re.search(rf"\bPlot {plot}\b", line)
        if match and ui.screen.buffer[row][match.start()].bold:
            return elapsed, len(ui.raw) - offset
    raise AssertionError(f"Missing focused Plot {plot}\n{ui.text()}")


def rss_kib(supervisor):
    try:
        (pid,) = subprocess.check_output(["pgrep", "-P", str(supervisor)], text=True).split()
        return int(subprocess.check_output(["ps", "-p", pid, "-o", "rss="], text=True))
    except (OSError, subprocess.CalledProcessError, ValueError):
        return None


def interactive(binary, pairs):
    start = time.perf_counter_ns()
    ui = Session(binary, 120, args=("--irrigation-large",))
    try:
        first, first_bytes = frame(ui, start, 0, 1)
        rss_start = rss_kib(ui.process.pid)
        idle_offset = len(ui.raw)
        idle_start = time.perf_counter_ns()
        ui.settle(0.5)
        idle_ns = time.perf_counter_ns() - idle_start
        idle_bytes = len(ui.raw) - idle_offset
        frames = []
        for _ in range(pairs):
            for key, plot in (("j", 2), ("k", 1)):
                offset = len(ui.raw)
                start = time.perf_counter_ns()
                ui._write(key)  # Session.send adds a settling interval after the write.
                frames.append(frame(ui, start, offset, plot))
        rss_end = rss_kib(ui.process.pid)

        ui.width, ui.height = 80, 24
        ui.screen.resize(lines=ui.height, columns=ui.width)
        dimensions = struct.pack("HHHH", ui.height, ui.width, 0, 0)
        offset = len(ui.raw)
        start = time.perf_counter_ns()
        fcntl.ioctl(ui.slave, termios.TIOCSWINSZ, dimensions)
        resize, resize_bytes = frame(ui, start, offset, 1)
        ui.send("\r")
        ui.wait("Reading Plot(1)")
        ui.quit()
        return dict(start_to_content_ns=first, startup_bytes=first_bytes,
                    idle_ns=idle_ns, idle_bytes=idle_bytes, rss_kib_before_after=[rss_start, rss_end],
                    key_to_paint_ns=distribution([ns for ns, _ in frames]),
                    key_output_bytes=distribution([size for _, size in frames]),
                    resize_to_paint_ns=resize, resize_bytes=resize_bytes)
    finally:
        ui.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", type=executable, help="Exact release examples/flow executable")
    parser.add_argument("--pairs", type=int, default=50, help="Pairs of j/k inputs (1–500)")
    args = parser.parse_args()
    if not 1 <= args.pairs <= 500:
        parser.error("--pairs must be between 1 and 500")
    digest = identify(args.binary)
    compiler = subprocess.check_output(["rustc", "-vV"], text=True)
    core = json.loads(subprocess.check_output([args.binary, "--measure"], timeout=120))
    if core["debug_assertions"]:
        parser.error("Use the Flow binary built with --release")
    for key in ("adjacent_ns", "aligned_ns"):
        runs = core[key]
        core[key] = {name: distribution([run[name] for run in runs]) for name in runs[0]}
    print(json.dumps(dict(profile="release", rustc=compiler, host=platform.system(),
                          sha256=digest, test_backend=core,
                          terminal=interactive(args.binary, args.pairs)), indent=2))


if __name__ == "__main__":
    main()
