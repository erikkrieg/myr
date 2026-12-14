"""Enforce the period picker's temporary advisory exception before cargo deny."""

from datetime import date, datetime, timezone
from pathlib import Path
import sys


CHRONO = "RUSTSEC-2026-0543"
EXPIRES = date(2027, 2, 1)


def check_policy(policy, today):
    for entry in policy["advisories"].get("ignore", []):
        advisory = entry if isinstance(entry, str) else entry["id"]
        if advisory == CHRONO and today >= EXPIRES:
            raise ValueError(
                f"{CHRONO} chrono exception expired on {EXPIRES} UTC. "
                "Resolve the calendar dependency and remove the exception from deny.toml. "
                "See docs/dependencies.md."
            )


if __name__ == "__main__":
    import tomllib

    source = Path(__file__).resolve().parents[1] / "deny.toml"
    policy = tomllib.loads(source.read_text(encoding="utf-8"))
    try:
        check_policy(policy, datetime.now(timezone.utc).date())
    except ValueError as error:
        sys.exit(str(error))
