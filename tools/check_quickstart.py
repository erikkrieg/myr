"""Check the two first-app guides against the starter, optionally in isolated PTYs."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]
STARTER = ROOT / "crates/myr/examples/starter"
GUIDES = {"readme": ROOT / "README.md", "tutorial": ROOT / "crates/myr/docs/getting-started.md"}
REMOTE = 'git = "https://github.com/erikkrieg/myr.git"\nbranch = "main"'
DEPENDENCY = f"""[dependencies.myr]
{REMOTE}
default-features = false
features = ["layout-config"]
"""
PAPER = "app { theme: 'paper' }"


def fence(path, text, language):
    blocks = re.findall(rf"^```{language}\n(.*?)^```$", text, re.M | re.S)
    if len(blocks) != 1:
        raise ValueError(f"{path}: expected one {language} block, found {len(blocks)}")
    return blocks[0]


def programs():
    starter = (STARTER / "main.rs").read_text(encoding="utf-8")
    layout = (STARTER / "app.myr").read_text(encoding="utf-8")
    # The copyable app omits the starter's catalog export and unit tests.
    main = starter.split("\n#[cfg(test)]", 1)[0]
    catalog = main.index("    fn catalog()")
    main = main[:catalog] + main[main.index("    fn new()", catalog):]
    body = main.index("\n", main.index("fn main()")) + 1
    short = main[:body] + main[main.index("    App::new()?.run()", body):]
    examples = {"starter": (DEPENDENCY, starter, layout)}
    for name, path in GUIDES.items():
        text = path.read_text(encoding="utf-8")
        dependency = fence(path, text, "toml")
        source = fence(path, text, "rust")
        config = fence(path, text, "text")
        if dependency != DEPENDENCY:
            raise ValueError(f"{path}: expected the HTTPS dependency with only layout-config")
        if source != short or config != layout:
            raise ValueError(f"{path}: compare the Rust and configuration with {STARTER}")
        if f"`{PAPER}`" not in text:
            raise ValueError(f"{path}: missing the Paper theme exercise")
        examples[name] = dependency, source, config
    return examples


def build_consumer(directory, name, dependency, source, config):
    app = directory / name
    (app / "src").mkdir(parents=True)
    (app / "src/main.rs").write_text(source, encoding="utf-8")
    (app / "src/app.myr").write_text(config, encoding="utf-8")
    local = dependency.replace(REMOTE, f'path = {json.dumps(str(ROOT / "crates/myr"))}')
    (app / "Cargo.toml").write_text(f"""[workspace]

[package]
name = "{name}"
version = "0.0.0"
edition = "2024"
publish = false

{local}""", encoding="utf-8")
    shutil.copyfile(ROOT / "Cargo.lock", app / "Cargo.lock")
    result = subprocess.run(
        ["cargo", "build", "--offline", "--jobs", "2", "--message-format=json-render-diagnostics"],
        cwd=app, check=True, text=True, stdout=subprocess.PIPE,
    )
    binary, = (Path(m["executable"]) for m in map(json.loads, result.stdout.splitlines())
               if m.get("executable") and m["target"]["name"] == name)
    return binary


def terminal_checks(examples):
    sys.path.insert(0, str(ROOT))
    from test_support.gate import identify
    from test_support.terminal import Session
    from tools.capture_docs import capture_starter

    first_screen = None
    with TemporaryDirectory(prefix="myr-quickstart-") as directory:
        for name, (dependency, source, config) in examples.items():
            for theme, layout, colors in [
                ("terminal", config, ("magenta", "default")),
                ("paper", PAPER + "\n" + config, ("6e43a3", "f5f1e9")),
            ]:
                case = f"quickstart-{name}-{theme}"
                binary = build_consumer(Path(directory), case, dependency, source, layout)
                identify(binary)
                ui = Session(binary, width=60, height=14, mouse=False)
                try:
                    ui.wait("Saved: Ada · platform")
                    ui.wait("profile")
                    ui.settle()
                    if first_screen is None:
                        first_screen = ui.text()
                    assert ui.text() == first_screen, f"{case}: initial form differs from starter"
                    border = ui.screen.buffer[0][0]
                    assert (border.fg, border.bg) == colors, (case, border)
                    ui.quit()
                finally:
                    ui.close()
                if name == "starter":
                    command = ":q" if theme == "terminal" else ":wq"
                    ui = Session(binary, width=28 if command == ":q" else 60, height=14, mouse=False)
                    try:
                        ui.wait("Saved: Ada")
                        if command == ":q":
                            ui.send(":qui\r")
                            ui.wait("Press Tab to complete")
                            ui.send("\x1b")
                            ui.wait("NORMAL")
                        ui.send(command)
                        ui.wait("Quit" if command == ":q" else "Save and close")
                        if command == ":q":
                            assert "Save and" not in ui.text(), ui.text()
                        ui.quit("\r")
                    finally:
                        ui.close()
                capture_starter(None, binary)
                print(f"Passed {case}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--terminal", action="store_true",
                        help="build local offline consumers and exercise both themes in each")
    args = parser.parse_args()
    checked = programs()
    print("README and tutorial match the starter", flush=True)
    if args.terminal:
        terminal_checks(checked)
