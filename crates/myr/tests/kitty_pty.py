"""Exercise the optional graphics layer through the standard Program runner."""
from base64 import b64decode
from pathlib import Path
import re
import sys

import pyte

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from test_support.runner import cases, run_suite
from test_support.terminal import Screen, Session


PACKET = re.compile(rb"\x1b_G(.*?)\x1b\\")


def image_ids(raw, action):
    commands = PACKET.findall(raw)
    assert all(b"q=2" in command for command in commands)
    return [re.search(rb"\bi=(\d+)", command)[1] for command in commands
            if command.startswith(action)]


def workflow(binary, artifacts, width, plain):
    env = {"TERM_PROGRAM": "rex" if width == 80 else "unknown"}
    if plain:
        env["NO_COLOR"] = "1"
    ui = Session(binary, width, env_overrides=env, mouse=False)
    try:
        ui.wait("Signal colors")
        ui.send("v")
        # pyte treats Kitty packets as printed text. Replay only the text layer.
        screen = Screen(width, ui.height)
        pyte.Stream(screen).feed(PACKET.sub(b"", ui.raw).decode())
        assert all(name in screen.display[2] for name in ("Coral", "Amber", "Jade"))
        ui.quit("q")
        before_exit = ui.raw.split(b"\x1b[?1049l")[0]
        if plain or width != 80:
            assert b"\x1b_G" not in ui.raw
            return

        colors = {b64decode(command.split(b";", 1)[1]) for command in PACKET.findall(before_exit)
                  if command.startswith(b"a=t,")}
        assert colors == {bytes(rgb) for rgb in ((244, 106, 104), (247, 192, 86), (48, 193, 157))}
        uploaded = image_ids(before_exit, b"a=t,")
        assert len(set(uploaded)) == len(uploaded) == 3
        assert sorted(uploaded) == sorted(image_ids(before_exit, b"a=p,"))
        assert sorted(uploaded) == sorted(image_ids(before_exit, b"a=d,d=I,"))
    finally:
        ui.close()


if __name__ == "__main__":
    checks = cases("kitty", workflow, ((80, False), (80, True), (120, False)))
    run_suite("kitty", checks, "target/debug/examples/kitty",
              ["cargo", "build", "--locked", "-p", "myr", "--features", "kitty", "--example", "kitty"])
