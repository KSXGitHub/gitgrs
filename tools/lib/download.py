"""Downloading pinned files."""

from __future__ import annotations

import hashlib
import urllib.request
from dataclasses import dataclass
from http.client import HTTPException
from pathlib import Path

from .console import say

CHUNK = 1 << 20
ATTEMPTS = 3
TIMEOUT_SECONDS = 60


class DownloadError(Exception):
    """A file that cannot be had, or is not the one that was pinned."""


@dataclass(frozen=True)
class Pinned:
    """One file, and the SHA-256 it has to hash to."""

    url: str
    sha256: str

    @property
    def name(self) -> str:
        return self.url.rpartition("/")[2]


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def kept(directory: Path | None, pinned: Pinned) -> bytes | None:
    """The copy in `directory`, where there is one and it still matches its pin."""
    if directory is None:
        return None
    path = directory / pinned.name
    if not path.is_file():
        return None
    data = path.read_bytes()
    return data if sha256(data) == pinned.sha256 else None


def _fetch(url: str, attempts: int = ATTEMPTS) -> bytes:
    if not url.startswith("https://"):
        raise DownloadError(f"{url} is not an https URL")
    try:
        with urllib.request.urlopen(url, timeout=TIMEOUT_SECONDS) as response:  # noqa: S310
            body: bytes = response.read()
            return body
    except (OSError, HTTPException) as error:
        if attempts <= 1:
            raise DownloadError(f"{url}: {error}") from error
        say(f"{url}: {error}; trying again")
        return _fetch(url, attempts - 1)


def obtain(pinned: Pinned, directory: Path | None) -> bytes:
    """The pinned file, from `directory` if it is kept there, else from its URL."""
    data = kept(directory, pinned)
    if data is not None:
        return data
    say(f"downloading {pinned.url}")
    data = _fetch(pinned.url)
    actual = sha256(data)
    if actual != pinned.sha256:
        raise DownloadError(f"{pinned.name} hashes to {actual}, not to the pinned {pinned.sha256}")
    if directory is not None:
        directory.mkdir(parents=True, exist_ok=True)
        (directory / pinned.name).write_bytes(data)
    return data
