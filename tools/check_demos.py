"""Exercise the five installed Myr demos in fresh pseudo-terminals."""
import argparse
from contextlib import closing
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from test_support.gate import executable, identify


DEMOS = {
    "myr-showcase": ("Retry after 30 seconds", "j", "201 · 87 ms", dict(width=100, height=38)),
    "myr-playground": ("500 visible", " j ", "2 marked", {}),
    "myr-layout": ("Layout playground / Overview", ":go Table only\r", "Layout playground / Table only", {}),
    "myr-background": ("Record list", "\r", "Saved revision 1", dict(mouse=False)),
    "myr-shared-data": ("1640 hours planned", "/Project 01\r", "Filter: Project 01", dict(mouse=False)),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", required=True, type=Path, help="Installed myr-demos bin directory")
    args = parser.parse_args()
    try:
        binaries = {name: executable(args.binary_dir / name) for name in DEMOS}
    except ValueError as error:
        parser.error(str(error))

    seen = {}
    for name, binary in binaries.items():
        digest = identify(binary)
        if digest in seen:
            parser.error(f"{name} and {seen[digest]} have identical executables")
        seen[digest] = name

    from test_support.terminal import Session

    for name, (ready, keys, expected, options) in DEMOS.items():
        # Session gives each demo an empty cwd and HOME and drops inherited XDG settings.
        with closing(Session(binaries[name], **options)) as ui:
            ui.wait(ready)
            ui.send(keys)
            ui.wait(expected)
            ui.quit("q")
        print(f"PASS {name}", flush=True)


if __name__ == "__main__":
    main()
