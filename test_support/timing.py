"""Wall-clock phases, separate from test assertions and terminal transport."""
from contextvars import ContextVar
from dataclasses import dataclass, field
import subprocess
import sys
import time

current_measurement = ContextVar("terminal_measurement", default=None)


@dataclass
class Measurement:
    started: float = field(default_factory=time.monotonic)
    sessions: list = field(default_factory=list)

    def finish(self, ended):
        intervals = []
        for start, end in sorted(self.sessions):
            if intervals and start <= intervals[-1][1]:
                intervals[-1][1] = max(end, intervals[-1][1])
            else:
                intervals.append([start, end])
        total = ended - self.started
        setup = intervals[0][0] - self.started if intervals else total
        terminal = sum(end - start for start, end in intervals)
        return dict(total=total, setup=setup, terminal=terminal,
                    checks=max(0, total - setup - terminal), sessions=len(self.sessions))


def run_command(label, command, cwd=None):
    print(f"{label}: {' '.join(map(str, command))}", flush=True)
    started = time.monotonic()
    result = subprocess.run(command, cwd=cwd)
    elapsed = time.monotonic() - started
    print(f"{label}: {elapsed:.2f}s (exit {result.returncode})", flush=True)
    result.check_returncode()
    return elapsed


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit("Usage: timing.py LABEL COMMAND [ARGS...]")
    try:
        run_command(sys.argv[1], sys.argv[2:])
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
