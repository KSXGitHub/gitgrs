#!/usr/bin/env python3
"""Run gitgrs on a screen that nobody sees, and write what it shows to a PNG.

It needs Xvfb. The program gets a home directory of its own, so that the picture does not
depend on the preferences of whoever runs this.
"""

from __future__ import annotations

import argparse
import contextlib
import os
import subprocess
import sys
import tempfile
import time
from collections.abc import Iterator
from pathlib import Path

from lib.console import say
from lib.framebuffer import FramebufferError, read_xwd, write_png


@contextlib.contextmanager
def screen(directory: Path, size: str) -> Iterator[str]:
    """Run an X server that keeps its screen in `directory`, and give its name."""
    reading, writing = os.pipe()
    command = ["Xvfb", "-displayfd", str(writing), "-nolisten", "tcp"]
    command += ["-screen", "0", f"{size}x24", "-fbdir", str(directory)]
    with subprocess.Popen(command, pass_fds=[writing], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as server:
        os.close(writing)
        try:
            with os.fdopen(reading) as name:
                yield f":{name.readline().strip()}"
        finally:
            server.terminate()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("arguments", nargs="*", help="what to give to gitgrs")
    parser.add_argument("--size", default="1366x960", help="of the screen, in pixels")
    parser.add_argument("--patience", type=float, default=3, help="seconds before the picture")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="gitgrs-screenshot-") as name:
        home = Path(name)
        with screen(home, options.size) as display:
            environment = {**os.environ, "DISPLAY": display, "HOME": str(home)}
            for variable in ("CONFIG", "DATA", "STATE", "CACHE"):
                environment.pop(f"XDG_{variable}_HOME", None)
            command = [options.binary.resolve(), *options.arguments]
            with subprocess.Popen(command, env=environment) as program:
                time.sleep(options.patience)
                status = program.poll()
                dump = (home / "Xvfb_screen0").read_bytes()
                program.terminate()
        if status is not None:
            say(f"error: gitgrs ended with status {status}")
            return 1
        try:
            picture = read_xwd(dump)
        except FramebufferError as error:
            say(f"error: {error}")
            return 1
    options.output.write_bytes(write_png(picture))
    say(f"wrote {options.output}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
