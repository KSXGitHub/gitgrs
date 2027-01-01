"""What a release uploads, and the command that publishes it."""

from __future__ import annotations

import hashlib
import shutil
from collections.abc import Sequence
from pathlib import Path

from .version import VersionError, is_prerelease, is_version, strip_ref_prefix

CHECKSUMS = "SHA256SUMS"


def collect(binary: Path, target: str, destination: Path) -> Path:
    """Put the binary and its checksum into an emptied `destination`. Returns the binary there."""
    shutil.rmtree(destination, ignore_errors=True)
    destination.mkdir(parents=True)
    asset = destination / f"{binary.name}-{target}"
    shutil.copyfile(binary, asset)
    asset.chmod(0o755)
    digest = hashlib.sha256(asset.read_bytes()).hexdigest()
    (destination / CHECKSUMS).write_text(f"{digest}  {asset.name}\n", encoding="utf-8")
    return asset


def publish_command(ref: str, assets: Sequence[Path]) -> list[str | Path]:
    """The `gh` command that creates the release of an existing tag and uploads `assets`."""
    version = strip_ref_prefix(ref)
    if not is_version(version):
        raise VersionError(f"{version!r} is not a version")
    if not assets:
        raise VersionError(f"there is nothing to upload for {version}")
    kind = ["--prerelease"] if is_prerelease(version) else []
    return ["gh", "release", "create", version, "--verify-tag", "--title", version, "--generate-notes", *kind, *assets]
