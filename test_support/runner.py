"""Explicit terminal case selection and timing; suite modules own all journeys."""
from __future__ import annotations

import argparse
from collections.abc import Callable
from dataclasses import dataclass
import json
import os
from pathlib import Path
import time

from test_support.gate import ROOT, capture_directory, executable, identify, timing_file
from test_support.timing import Measurement, current_measurement, run_command

COLOR_WIDTHS = ((80, False), (120, False))


@dataclass(frozen=True)
class Case:
    workflow: str
    width: int
    plain: bool
    run: Callable[[Path, Path | None, int, bool], None]

    @property
    def color(self):
        return "plain" if self.plain else "color"

    @property
    def name(self):
        return f"{self.workflow}/{self.width}/{self.color}"


def cases(name, run, variants=COLOR_WIDTHS):
    return [Case(name, width, plain, run) for width, plain in variants]


def select_cases(available, workflows=None, widths=None, colors=None):
    if not available or len({case.name for case in available}) != len(available):
        raise ValueError("Suite must register a nonempty set of unique cases")
    for selected, known, label in [
        (workflows, {c.workflow for c in available}, "workflow"),
        (widths, {c.width for c in available}, "width"),
        (colors, {c.color for c in available}, "color"),
    ]:
        unknown = set(selected or []) - known
        if unknown:
            raise ValueError(f"Unknown {label}: {', '.join(map(str, sorted(unknown)))}; use --list")
    result = [c for c in available if
              (not workflows or c.workflow in workflows) and
              (not widths or c.width in widths) and
              (not colors or c.color in colors)]
    if not result:
        raise ValueError("No cases match these selectors; use --list to see supported combinations")
    missing = set(workflows or []) - {c.workflow for c in result}
    if missing:
        raise ValueError(f"No cases for selected workflows: {', '.join(sorted(missing))}; use --list")
    return result


def run_suite(name, available, default_binary, build, argv=None):
    parser = argparse.ArgumentParser(description=f"{name} terminal workflows; omit selectors for the full registered matrix.")
    parser.add_argument("binary", type=Path, nargs="?", help="Exact executable (required unless listing or building)")
    parser.add_argument("--workflow", action="append", help="Named workflow; repeat to select several")
    parser.add_argument("--width", type=int, action="append", help="Registered terminal width; repeat to select several")
    parser.add_argument("--color", choices=["color", "plain"], action="append")
    parser.add_argument("--list", action="store_true", help="List matching cases without building or running")
    parser.add_argument("--build", action="store_true", help="Build the suite's executable after validating selectors")
    parser.add_argument("--artifacts", type=capture_directory, help="New or empty screenshot directory outside the checkout")
    parser.add_argument("--timings", type=timing_file, help="New JSON timing report outside the checkout")
    args = parser.parse_args(argv)
    try:
        selected = select_cases(available, args.workflow, args.width, args.color)
    except ValueError as error:
        parser.error(str(error))
    print(f"{name}: selected {len(selected)}/{len(available)} cases", flush=True)
    for case in selected:
        print(f"  {case.name}", flush=True)
    if args.list:
        return
    if not args.build and not args.binary:
        parser.error("Supply the exact executable or --build")
    if args.build and args.binary:
        parser.error("Omit --build when supplying an executable")
    report = dict(suite=name, selected=[case.name for case in selected], build_seconds=None, cases=[])
    try:
        if args.build:
            target = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
            report["build_seconds"] = run_command(f"Build {name}", [*build, "--target-dir", str(target)], ROOT)
            args.binary = target / Path(default_binary).relative_to("target")
        try:
            binary = executable(args.binary)
        except ValueError as error:
            parser.error(str(error))
        report.update(binary=str(binary), sha256=identify(binary))
        for case in selected:
            measurement = Measurement()
            token = current_measurement.set(measurement)
            status = "FAIL"
            try:
                case.run(binary, args.artifacts, case.width, case.plain)
                status = "PASS"
            finally:
                timing = measurement.finish(time.monotonic())
                current_measurement.reset(token)
                report["cases"].append(dict(name=case.name, status=status, **timing))
                print(f"{status} {name}:{case.name} {timing['total']:.2f}s "
                      f"(setup {timing['setup']:.2f}s, terminal {timing['terminal']:.2f}s, "
                      f"checks {timing['checks']:.2f}s)", flush=True)
    finally:
        passed = sum(case["status"] == "PASS" for case in report["cases"])
        print(f"{name}: {passed}/{len(selected)} selected cases passed; "
              f"{sum(case['total'] for case in report['cases']):.2f}s test time", flush=True)
        if args.timings:
            args.timings.parent.mkdir(parents=True, exist_ok=True)
            with args.timings.open("x") as output:
                json.dump(report, output, indent=2)
                output.write("\n")
