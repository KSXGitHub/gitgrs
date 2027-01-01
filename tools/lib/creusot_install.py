"""Installing Creusot, its nightly and its solvers from pinned downloads."""

from __future__ import annotations

import io
import os
import tarfile
import zipfile
from collections.abc import Mapping
from pathlib import Path

from . import creusot_pins
from .console import say
from .creusot_pins import Solver
from .download import DownloadError, obtain
from .run import run


def data_home(environment: Mapping[str, str], home: Path) -> Path:
    """Where `cargo creusot` looks for its tools, by the rules it follows."""
    if chosen := environment.get("CREUSOT_DATA_HOME"):
        return Path(chosen)
    if shared := environment.get("XDG_DATA_HOME"):
        return Path(shared) / "creusot"
    return home / ".local" / "share" / "creusot"


def unpack(archive: bytes, prefix: Path) -> None:
    """Unpack a tar file. The `data` filter refuses a member that leaves `prefix`."""
    prefix.mkdir(parents=True, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(archive)) as opened:
        opened.extractall(prefix, filter="data")


def solver_program(solver: Solver, downloaded: bytes) -> bytes:
    if solver.member is None:
        return downloaded
    with zipfile.ZipFile(io.BytesIO(downloaded)) as opened:
        try:
            return opened.read(solver.member)
        except KeyError as error:
            raise DownloadError(f"{solver.download.name} holds no {solver.member}") from error


def write_program(path: Path, program: bytes) -> None:
    """Replace rather than rewrite, since a running program cannot be written to."""
    path.unlink(missing_ok=True)
    path.write_bytes(program)
    path.chmod(0o755)


def link_programs(source: Path, destination: Path) -> None:
    destination.mkdir(parents=True, exist_ok=True)
    for program in sorted(source.iterdir()):
        link = destination / program.name
        link.unlink(missing_ok=True)
        link.symlink_to(program)


def install(downloads: Path | None) -> Path:
    """Install everything and return the directory to put on PATH."""
    home = data_home(os.environ, Path.home())
    programs = home / "bin"
    why3 = Path(creusot_pins.WHY3_PREFIX)
    try:
        why3.mkdir(parents=True, exist_ok=True)
    except PermissionError as error:
        raise DownloadError(f"{why3} has to exist and be writable: {error}") from error

    for archive in creusot_pins.DATA_HOME_ARCHIVES:
        unpack(obtain(archive, downloads), home)
    unpack(obtain(creusot_pins.WHY3_ARCHIVE, downloads), why3)
    link_programs(why3 / "bin", programs)
    for solver in creusot_pins.SOLVERS:
        write_program(programs / solver.command, solver_program(solver, obtain(solver.download, downloads)))
    run(["rustup", "toolchain", "install", creusot_pins.NIGHTLY, "--profile", "minimal", "--no-self-update"])
    say(f"installed Creusot {creusot_pins.RELEASE} into {home}")
    return programs
