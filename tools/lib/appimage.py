"""An AppImage: a program with its launcher and its icon, in one file that can be run."""

from __future__ import annotations

import os
import shutil
import tempfile
from pathlib import Path

from .download import Pinned, obtain
from .run import CommandError, output, run

ARCHITECTURE = "x86_64"
BUILDER = Pinned(
    f"https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-{ARCHITECTURE}.AppImage",
    "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
)
# What an AppImage begins with. It makes the files in there visible and starts the program.
# The licences of its parts are in `RUNTIME_LICENCES`, which belongs to this release of it.
RUNTIME = Pinned(
    f"https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-{ARCHITECTURE}",
    "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
)
RUNTIME_LICENCES = "appimage-runtime.txt"

# The builder and what it builds are both AppImages. This one starts them where there is no FUSE,
# as in a container.
WITHOUT_FUSE = {"APPIMAGE_EXTRACT_AND_RUN": "1"}


def build(binary: Path, assets: Path, version: str, destination: Path, downloads: Path) -> None:
    """Write the AppImage of `binary`, whose launcher and icon are in `assets`, and try it."""
    # With this and the date below, two builds of the same files are the same.
    os.umask(0o022)
    builder, runtime = (_program(pinned, downloads) for pinned in (BUILDER, RUNTIME))
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        app = Path(directory) / f"{binary.name}.AppDir"
        lay_out(app, binary, assets)
        environment = {
            **WITHOUT_FUSE,
            "ARCH": ARCHITECTURE,
            "VERSION": version,
            "SOURCE_DATE_EPOCH": "0",
        }
        command: list[str | Path] = [builder, "--no-appstream", "--runtime-file", runtime, app, destination]
        run(command, extra_env=environment)
    check(destination, f"{binary.name} {version}")


def lay_out(app: Path, binary: Path, assets: Path) -> None:
    """Put everything where a package would, and where an AppImage has to have it."""
    name = binary.name
    places = {
        binary: app / "usr/bin" / name,
        assets / f"{name}.desktop": app / "usr/share/applications" / f"{name}.desktop",
        assets / f"{name}.svg": app / "usr/share/icons/hicolor/scalable/apps" / f"{name}.svg",
    }
    for source, place in places.items():
        place.parent.mkdir(parents=True)
        shutil.copyfile(source, place)
        (app / place.name).symlink_to(place.relative_to(app))
    documents = app / "usr/share/doc" / name
    documents.mkdir(parents=True)
    shutil.copyfile(assets / RUNTIME_LICENCES, documents / RUNTIME_LICENCES)
    places[binary].chmod(0o755)
    (app / name).rename(app / "AppRun")


def check(appimage: Path, expected: str) -> None:
    """Start the program in an AppImage, which has to say that it is the expected one."""
    answer = output([appimage.resolve(), "--version"], extra_env=WITHOUT_FUSE).strip()
    if answer != expected:
        raise CommandError(f"{appimage} says that it is {answer!r}, not {expected!r}")


def _program(pinned: Pinned, downloads: Path) -> Path:
    obtain(pinned, downloads)
    path = downloads / pinned.name
    path.chmod(0o755)
    return path
