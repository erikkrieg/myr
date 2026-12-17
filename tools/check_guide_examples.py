"""Run the configuration guide consumers offline with a prebuilt myr-config."""

import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
import tomllib
import unittest


ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "crates/myr/docs"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
CLI = TARGET / "debug/myr-config"


def section(path, heading):
    return path.read_text(encoding="utf-8").split(f"\n## {heading}\n", 1)[1].split("\n## ", 1)[0]


def fences(text, language):
    return re.findall(rf"^```{language}\n(.*?)^```$", text, re.M | re.S)


def fence(text, language):
    block, = fences(text, language)
    return block


class GuideExamples(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix="myr-guide-")
        self.addCleanup(directory.cleanup)
        self.app = Path(directory.name)
        self.ui = self.app / "ui.myr"
        self.embedded = self.app / "app.myr"

    def consumer(self, name, manifest, program):
        dependency = tomllib.loads(fence(manifest, "toml"))["dependencies"]["myr"]
        self.assertEqual(dependency.pop("git"), "https://github.com/erikkrieg/myr.git")
        self.assertEqual(dependency.pop("branch"), "main")
        self.assertEqual(dependency, {"default-features": False, "features": ["layout-config"]})
        dependency["path"] = str(ROOT / "crates/myr")
        options = "".join(f"{k} = {json.dumps(v)}\n" for k, v in dependency.items())
        (self.app / "Cargo.toml").write_text(
            f'[workspace]\n[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2024"\n'
            f"[dependencies.myr]\n{options}", encoding="utf-8"
        )
        shutil.copyfile(ROOT / "Cargo.lock", self.app / "Cargo.lock")
        (self.app / "src").mkdir()
        (self.app / "src/main.rs").write_text(fence(program, "rust"), encoding="utf-8")

    def build(self, *targets):
        subprocess.run(
            ["cargo", "build", "--offline", "--jobs", "2", "--target-dir", TARGET, *targets],
            cwd=self.app, check=True,
        )

    def output(self, *command):
        return subprocess.check_output(command, cwd=self.app, text=True).strip()

    def test_typed_settings_and_navigation(self):
        typed = section(DOCS / "recipes/configuration.md", "Bind typed widget settings")
        navigation = section(DOCS / "recipes/input-routing.md", "Configure navigation")
        layers = section(DOCS / "layout.md", "Embedded screens and overrides")
        app, user = fences(typed, "text")
        embedded, override = fences(layers, "text")
        self.assertEqual(app, embedded)
        self.consumer("profile-settings", typed, typed)
        self.embedded.write_text(embedded, encoding="utf-8")
        (self.app / "examples").mkdir()
        (self.app / "examples/navigation.rs").write_text(fence(navigation, "rust"), encoding="utf-8")
        self.build("--bin", "profile-settings", "--example", "navigation")
        profile = TARGET / "debug/profile-settings"
        for source, expected in [("", "wrap = true"), (user, "wrap = false"), (override, "wrap = true")]:
            self.ui.write_text(source, encoding="utf-8")
            self.assertEqual(self.output(profile), expected)
        for setting, reason in [("wrap: 'no'", "boolean"), ("wrapLines: true", "unknown field")]:
            self.ui.write_text(f"pane profile {{ {setting} }}", encoding="utf-8")
            invalid = subprocess.run([profile], cwd=self.app, capture_output=True, text=True)
            self.assertNotEqual(invalid.returncode, 0)
            self.assertIn("ui.myr", invalid.stderr)
            self.assertIn(reason, invalid.stderr)

        trace = TARGET / "debug/examples/navigation"
        runs = []
        for command in fence(navigation, "sh").splitlines():
            args = shlex.split(command)
            self.assertEqual(args[:5], ["cargo", "run", "--example", "navigation", "--"])
            runs.append(self.output(trace, *args[5:]).splitlines())
        default, screen, hl = runs
        self.assertEqual(hl[:2], ["h a NORMAL Action(Parent, 1)", "l a NORMAL Message(1)"])
        self.assertEqual(screen[:-1], [
            "l b SCREEN · NORMAL Handled", "Enter b PANE · NORMAL Handled",
            "Enter b PANE · NORMAL Message(1)", "/ b PANE · FILTER Handled",
            "q b PANE · FILTER Handled", "Esc b PANE · NORMAL Handled",
            "Esc b SCREEN · NORMAL Handled", "h a SCREEN · NORMAL Handled",
            "Space a PANE · NORMAL Handled", "Esc a SCREEN · NORMAL Handled",
            "Esc a SCREEN · NORMAL Action(Parent, 1)",
        ])
        self.assertEqual(default[:-1], [
            "L b PANE · NORMAL Handled", "J d PANE · NORMAL Handled",
            "H c PANE · NORMAL Handled", "K a PANE · NORMAL Handled",
            "Esc a PANE · NORMAL Action(Parent, 1)",
        ])
        for run in runs:
            self.assertTrue(run[-1].endswith('Action(Custom("quit"), 1)'), run)
        self.assertIn("Action(Parent, 1)", self.output(trace, override, "Esc"))
        self.assertNotIn("Parent", self.output(trace, override.replace("true", "false"), "Esc"))

    def test_catalog_explanations(self):
        guide = ROOT / "docs/catalogs.md"
        export = section(guide, "Export from your app")
        explain = section(guide, "Explain an override")
        self.consumer("banner-catalog", export, section(guide, "Describe application settings"))
        self.embedded.write_text(fence(export, "text"), encoding="utf-8")
        self.ui.write_text("", encoding="utf-8")
        self.build()
        self.output(TARGET / "debug/banner-catalog")
        commands = []
        for block in fences(explain, "sh"):
            for line in block.splitlines():
                program, *args = shlex.split(line)
                self.assertEqual(program, "myr-config")
                commands.append(args)
        check, banner, title = commands
        self.output(CLI, *check)
        default = json.loads(self.output(CLI, *banner))
        self.assertEqual(default["value"], '"Activity"')
        self.assertEqual(default["layer"], "Application")
        self.assertEqual(default["source"]["name"], "app.myr")
        self.assertEqual(default["description"], "Heading above the logs")
        self.ui.write_text(fence(explain, "text"), encoding="utf-8")
        self.output(CLI, *check)
        self.assertEqual(json.loads(self.output(CLI, *banner)), json.loads(fence(explain, "json")))
        self.assertEqual(json.loads(self.output(CLI, *title))["value"], '"Logs"')

        settings = section(DOCS / "layout.md", "Application settings")
        tables = [block for block in settings.split("\n\n") if block.startswith("| Myr key |")]
        self.assertEqual(len(tables), 1, "Expected one table of reserved Myr keys")
        reserved = []
        for row in tables[0].splitlines()[2:]:
            cell = row.split("|", 2)[1].strip()
            self.assertRegex(cell, r"^`\w+`$")
            reserved.append(cell[1:-1])
        self.assertCountEqual(reserved, ["startScreen", "theme", "themes", "floatingOverlay", "graphics", "navigationKeys"])
        for key in reserved:
            setting = json.loads(self.output(CLI, *banner[:-1], f"/{key}"))
            self.assertTrue(setting["description"])
            if key == "graphics":
                self.assertEqual(setting["value"], '"text"')
                self.assertIn("kitty", setting["description"])
            if key == "navigationKeys":
                self.assertEqual(setting["value"], '"shiftHjkl"')
                self.assertIn("shiftHjkl (default)", setting["description"])

        self.ui.write_text("", encoding="utf-8")
        self.embedded.write_text(fence(export, "text").replace("Activity", "Events"), encoding="utf-8")
        self.assertEqual(json.loads(self.output(CLI, *banner)), default)
        self.build()
        self.output(TARGET / "debug/banner-catalog")
        self.assertEqual(json.loads(self.output(CLI, *banner))["value"], '"Events"')


if __name__ == "__main__":
    unittest.main()
