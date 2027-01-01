"""The version of the software: its shape, and the two files that state it."""

from __future__ import annotations

import re
import tomllib
from pathlib import Path
from typing import Any

MANIFEST = "Cargo.toml"
LOCKFILE = "Cargo.lock"
MEMBER_PREFIX = "gitgrs"
TAG_PREFIX = "refs/tags/"

_NUMBER = r"(?:0|[1-9][0-9]*)"
_IDENTIFIER = r"(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
# SemVer without build metadata, which a tag here never carries.
_VERSION = re.compile(rf"{_NUMBER}\.{_NUMBER}\.{_NUMBER}(?:-{_IDENTIFIER}(?:\.{_IDENTIFIER})*)?")


class VersionError(Exception):
    """A manifest or a lockfile that does not state a version."""


def is_version(candidate: str) -> bool:
    """Whether the whole string is `X.Y.Z` or `X.Y.Z-suffix`."""
    return _VERSION.fullmatch(candidate) is not None


def is_prerelease(version: str) -> bool:
    return "-" in version


def strip_ref_prefix(ref: str) -> str:
    """Reduce `refs/tags/0.1.2` to `0.1.2`, and leave a bare tag alone."""
    return ref.removeprefix(TAG_PREFIX)


def _parse(text: str, name: str) -> dict[str, Any]:
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        raise VersionError(f"{name} is not valid TOML: {error}") from error


def manifest_version(text: str) -> str:
    """The version every workspace member inherits."""
    version = _parse(text, MANIFEST).get("workspace", {}).get("package", {}).get("version")
    if not isinstance(version, str):
        raise VersionError(f"{MANIFEST} states no workspace.package.version")
    return version


def with_version(text: str, chosen: str) -> str:
    """The manifest with `workspace.package.version` set to `chosen`."""
    if not is_version(chosen):
        raise VersionError(f"{chosen!r} is not a version")
    stated = manifest_version(text)
    opening, heading, section = text.partition("[workspace.package]\n")
    replaced = section.replace(f'version = "{stated}"', f'version = "{chosen}"', 1)
    changed = f"{opening}{heading}{replaced}"
    if manifest_version(changed) != chosen:
        raise VersionError(f"{MANIFEST} spells its version in a way this tool does not replace")
    return changed


def lockfile_versions(text: str) -> dict[str, str]:
    """The locked version of each workspace member, which are the packages without a source."""
    packages = _parse(text, LOCKFILE).get("package", [])
    members = {package["name"]: package["version"] for package in packages if "source" not in package}
    if not any(name.startswith(MEMBER_PREFIX) for name in members):
        raise VersionError(f"{LOCKFILE} locks no workspace member")
    return members


def without_member_versions(text: str) -> dict[str, Any]:
    """What a lockfile says apart from the version of each workspace member."""
    lockfile = _parse(text, LOCKFILE)
    for package in lockfile.get("package", []):
        if "source" not in package:
            del package["version"]
    return lockfile


def read_manifest_version(root: Path) -> str:
    return manifest_version((root / MANIFEST).read_text(encoding="utf-8"))
