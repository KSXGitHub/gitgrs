"""What a release uploads, and the command that publishes it."""

from __future__ import annotations

import hashlib
import shutil
from collections.abc import Sequence
from pathlib import Path

from .version import VersionError, is_prerelease, is_version, strip_ref_prefix

CHECKSUMS = "SHA256SUMS"


def collect(binary: Path, target: str, appimage: Path, destination: Path) -> list[Path]:
    """Put the binary, its AppImage and their checksums into an emptied `destination`.

    Returns the two programs there.
    """
    shutil.rmtree(destination, ignore_errors=True)
    destination.mkdir(parents=True)
    assets = {destination / f"{binary.name}-{target}": binary, destination / appimage.name: appimage}
    checksums = []
    for asset, source in assets.items():
        shutil.copyfile(source, asset)
        asset.chmod(0o755)
        checksums.append(f"{hashlib.sha256(asset.read_bytes()).hexdigest()}  {asset.name}\n")
    (destination / CHECKSUMS).write_text("".join(checksums), encoding="utf-8")
    return list(assets)


def publish_command(ref: str, assets: Sequence[Path]) -> list[str | Path]:
    """The `gh` command that creates the release of an existing tag and uploads `assets`."""
    version = strip_ref_prefix(ref)
    if not is_version(version):
        raise VersionError(f"{version!r} is not a version")
    if not assets:
        raise VersionError(f"there is nothing to upload for {version}")
    kind = ["--prerelease"] if is_prerelease(version) else []
    return ["gh", "release", "create", version, "--verify-tag", "--title", version, "--generate-notes", *kind, *assets]
