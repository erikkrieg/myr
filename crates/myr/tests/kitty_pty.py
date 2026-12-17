"""Exercise the optional graphics layer through the standard Program runner."""
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.runner import cases, run_suite
from test_support.terminal import Session


def image_ids(raw, action):
    commands = re.findall(rb"\x1b_G(.*?)\x1b\\", raw)
    assert all(b"q=2" in command for command in commands)
    return [re.search(rb"\bi=(\d+)", command)[1] for command in commands
            if command.startswith(action)]


def workflow(binary, artifacts, width, plain):
    env = {"TERM_PROGRAM": "rex" if width == 80 else "unknown"}
    if plain:
        env["NO_COLOR"] = "1"
    ui = Session(binary, width, env_overrides=env, mouse=False)
    try:
        ui.wait("Jade")
        assert b"\x1b_G" not in ui.raw
        if plain or width != 80:
            assert "graphics" not in ui.text()
            ui.send("v")
            ui.quit("q")
            assert b"\x1b_G" not in ui.raw
            return

        ui.wait("graphics")
        ui.send("v")
        uploaded = image_ids(ui.raw, b"a=t,")
        assert len(set(uploaded)) == 3
        assert sorted(uploaded) == sorted(image_ids(ui.raw, b"a=p,"))
        ui.send("v")
        assert sorted(uploaded) == sorted(image_ids(ui.raw, b"a=d,d=I,"))
        ui.send("v")
        ui.quit("q")
        before_exit = ui.raw.split(b"\x1b[?1049l")[0]
        uploaded = image_ids(before_exit, b"a=t,")
        assert len(uploaded) == 6
        assert sorted(uploaded) == sorted(image_ids(before_exit, b"a=d,d=I,"))
    finally:
        ui.close()


if __name__ == "__main__":
    checks = cases("kitty", workflow, ((80, False), (80, True), (120, False)))
    run_suite("kitty", checks, "target/debug/examples/kitty",
              ["cargo", "build", "--locked", "-p", "myr", "--features", "kitty", "--example", "kitty"])
