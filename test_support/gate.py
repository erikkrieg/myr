"""Inputs and outputs shared by the terminal drivers."""
import argparse
from contextlib import closing
import hashlib
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading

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


class Termination:
    """Defer SIGTERM until a newly spawned process has a known owner."""

    def __init__(self):
        self._active = False
        self._pending = False
        if (threading.current_thread() is threading.main_thread()
                and signal.getsignal(signal.SIGTERM) == signal.SIG_DFL):
            signal.signal(signal.SIGTERM, self._request)

    def _request(self, signum, frame):
        if self._active:
            self._active = False
            raise SystemExit(128 + signum)
        self._pending = True

    def activate(self):
        self._active = True
        if self._pending:
            self._pending = False
            self._request(signal.SIGTERM, None)

    def defer(self):
        self._active = False

    def close(self):
        if signal.getsignal(signal.SIGTERM) == self._request:
            signal.signal(signal.SIGTERM, signal.SIG_DFL)
        if self._pending and sys.exc_info()[0] is None:
            raise SystemExit(128 + signal.SIGTERM)


def run_driver(arguments):
    command = [sys.executable, "-B", *arguments]
    print(f"PTY driver {arguments[0]}", file=sys.stderr, flush=True)
    with closing(Termination()) as stop, subprocess.Popen(
        command, cwd=ROOT, start_new_session=True,
    ) as child:
        try:
            stop.activate()
            status = child.wait()
        except (KeyboardInterrupt, SystemExit):
            stop.defer()
            child.terminate()
            try:
                child.wait(timeout=8)
            except subprocess.TimeoutExpired:
                child.kill()
            raise
        if status:
            raise subprocess.CalledProcessError(status, command)
