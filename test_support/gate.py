"""Inputs and outputs shared by the terminal drivers."""
import argparse
import hashlib
import os
from pathlib import Path
import sys

if not __debug__:
    raise SystemExit("Enable Python assertions for the terminal tests")

ROOT = Path(__file__).resolve().parents[1]


def executable(path):
    binary = Path(path).resolve()
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise ValueError(f"Expected an executable file: {binary}")
    return binary


def identify(binary):
    digest = hashlib.sha256()
    with binary.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    print(f"PTY executable {binary} sha256={digest.hexdigest()}", file=sys.stderr, flush=True)
    return digest.hexdigest()


def outside_checkout(path):
    destination = Path(path).resolve()
    if destination.is_relative_to(ROOT):
        raise argparse.ArgumentTypeError("Choose a disposable output path outside the checkout")
    return destination


def capture_directory(path):
    destination = outside_checkout(path)
    if destination.exists() and (not destination.is_dir() or any(destination.iterdir())):
        raise argparse.ArgumentTypeError("Choose a new or empty directory for captures")
    return destination


def timing_file(path):
    destination = outside_checkout(path)
    if destination.exists():
        raise argparse.ArgumentTypeError("Choose a new timing file")
    return destination
