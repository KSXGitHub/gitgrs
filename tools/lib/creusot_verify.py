"""Running `cargo creusot` over every verified crate, and believing its output.

`cargo creusot` exits 0 when `why3find` cannot read a file it was given, so a run
counts only if it proved as many files as it generated. A warning fails the run
too: nothing else compiles the code under `cfg(creusot)`.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path
from string import digits
from typing import Any

from .console import say
from .creusot_install import data_home
from .run import CommandError, output
from .take import take_literal, take_while

VERIFIER = "creusot-std"
VERIFIER_TARGET = "cfg(creusot)"


def verified_packages(metadata: Mapping[str, Any]) -> list[str]:
    """The members that take `creusot-std`, each after the verified ones it depends on.

    A run writes the proof obligations of its own member only, and writes none at
    all for a member an earlier run already built as a dependency.
    """
    dependencies: dict[str, set[str]] = {}
    verified: set[str] = set()
    for package in metadata["packages"]:
        name = package["name"]
        dependencies[name] = {entry["name"] for entry in package["dependencies"] if entry["kind"] is None}
        if any(entry["name"] == VERIFIER and entry["target"] == VERIFIER_TARGET for entry in package["dependencies"]):
            verified.add(name)

    order: list[str] = []
    seen: set[str] = set()

    def visit(name: str) -> None:
        if name in seen:
            return
        seen.add(name)
        for dependency in sorted(dependencies.get(name, ())):
            visit(dependency)
        if name in verified:
            order.append(name)

    for name in sorted(verified):
        visit(name)
    return order


def proved_files(text: str) -> int:
    """The count in why3find's closing line, `Proved (12 files)`, or 0 without one."""
    for line in text.splitlines():
        opening = take_literal(line, "Proved (")
        count = take_while(opening[1], digits) if opening else None
        if count and count[1].startswith(" file"):
            return int(count[0])
    return 0


def warned(text: str) -> bool:
    """Whether cargo summed up warnings of a crate, rather than of a manifest."""
    return any(
        line.startswith("warning: `") and " generated " in line and "(manifest)" not in line
        for line in text.splitlines()
    )


def remembers_a_busy_machine(text: str) -> bool:
    """Whether `why3find` could not time a prover. It keeps that result, and fails with it from then on."""
    return "can not calibrate prover" in text


def forget_provers(root: Path) -> None:
    """Remove what `why3find` keeps between runs: how fast the provers are, and what they proved."""
    shutil.rmtree(root / ".why3find", ignore_errors=True)


def generated_files(root: Path, package: str) -> int:
    directory = root / "verif" / f"{package.replace('-', '_')}_rlib"
    return sum(1 for _ in directory.rglob("*.coma")) if directory.is_dir() else 0


def problems(package: str, *, generated: int, proved: int, had_warnings: bool) -> list[str]:
    found = []
    if had_warnings:
        found.append(f"rustc warned about {package} or a crate it depends on")
    if generated == 0 or proved != generated:
        found.append(f"{package}: proved {proved} of the {generated} files it generated")
    return found


def _environment() -> dict[str, str]:
    """`cargo creusot` picks its nightly through rustup's `cargo`, and needs its tools."""
    tools = data_home(os.environ, Path.home()) / "bin"
    path = os.pathsep.join([str(tools), os.environ["PATH"]])
    rustup = shutil.which("rustup")
    if rustup is not None:
        path = os.pathsep.join([str(Path(rustup).parent), path])
    return {**os.environ, "PATH": path, "CARGO_TERM_COLOR": "never"}


def _stream(command: Sequence[str], environment: Mapping[str, str], root: Path) -> tuple[int, str]:
    """Run `command`, showing its output as it comes and returning all of it."""
    lines: list[str] = []
    with subprocess.Popen(
        command, cwd=root, env=environment, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    ) as process:
        for line in process.stdout or ():
            sys.stderr.write(line)
            lines.append(line)
    return process.returncode, "".join(lines)


def verify(root: Path, only: Sequence[str], arguments: Sequence[str]) -> int:
    metadata = json.loads(output(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=root))
    packages = verified_packages(metadata)
    unknown = sorted(set(only) - set(packages))
    if unknown:
        raise CommandError(f"not a verified crate: {', '.join(unknown)}")
    if not packages:
        raise CommandError(f"no member depends on {VERIFIER} under {VERIFIER_TARGET}")

    environment = _environment()
    for package in packages:
        if only and package not in only:
            continue
        command = ["cargo", "creusot", "-p", package, *arguments]
        say("+ " + " ".join(command))
        status, text = _stream(command, environment, root)
        if remembers_a_busy_machine(text):
            forget_provers(root)
            say("error: the machine was too busy to time a prover; .why3find is removed, so run this again")
        if status != 0:
            return status
        found = problems(
            package, generated=generated_files(root, package), proved=proved_files(text), had_warnings=warned(text)
        )
        for problem in found:
            say(f"error: {problem}")
        if found:
            return 1
    return 0
