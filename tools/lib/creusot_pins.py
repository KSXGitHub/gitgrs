"""What `just install-creusot` installs.

The archives are the assets of one release of KSXGitHub/creusot-prebuilt, and
the nightly is the one that release was built against, so the three constants at
the top move together. The solvers are the versions Creusot 0.15 was tested with.
"""

from __future__ import annotations

from dataclasses import dataclass

from .download import Pinned

RELEASE = "0.15.0-0"
NIGHTLY = "nightly-2026-08-03"
WHY3_PREFIX = "/opt/creusot-why3/_opam"
"""Why3 has this path compiled in, so its archive works nowhere else."""

_RELEASE_URL = f"https://github.com/KSXGitHub/creusot-prebuilt/releases/download/{RELEASE}"
_LINUX = f"{RELEASE}-x86_64-unknown-linux-gnu"


def _asset(file: str, sha256: str) -> Pinned:
    return Pinned(f"{_RELEASE_URL}/{file}", sha256)


DATA_HOME_ARCHIVES = (
    _asset(
        f"cargo-creusot-{_LINUX}.tar.gz",
        "5d6fc7444d3ba971d82d6e00a7ae7284a4e115fd3cd26de27b96dc4d95e1e8fe",
    ),
    _asset(
        f"creusot-rustc-{_LINUX}.tar.gz",
        "f522e563ff7cf9eb04246cfd89d0797f964784fe35788699d5b7bc6eac71b98a",
    ),
    _asset(
        f"creusot-prelude-{RELEASE}-noarch.tar.gz",
        "bcd3828c507f4c0b401e0a8264f8dad56b7854421877e10ab33d23f6ec7911af",
    ),
    _asset(
        f"why3find-{_LINUX}.tar.gz",
        "42d3a1350bc6a735107e1614790ace33203b6d138c0b6cd9b41b4cb9fcf97665",
    ),
)

WHY3_ARCHIVE = _asset(
    f"why3-{_LINUX}.tar.gz",
    "47019b5caef45f2fcb7374c6c7e6795e437cf8485c421b74db9a9397155f4071",
)


@dataclass(frozen=True)
class Solver:
    """A prover, and the member that holds it where the download is a zip file."""

    command: str
    download: Pinned
    member: str | None = None


SOLVERS = (
    Solver(
        "alt-ergo",
        Pinned(
            "https://github.com/OCamlPro/alt-ergo/releases/download/v2.6.4/alt-ergo-v2.6.4-x86_64-linux-musl",
            "80d41dd9cf4b024be7412e499f81960ddc63978f5d78a29311a05aaab125681a",
        ),
    ),
    Solver(
        "cvc4",
        Pinned(
            "https://github.com/CVC4/CVC4-archived/releases/download/1.8/cvc4-1.8-x86_64-linux-opt",
            "d38a79cf984592785eda41ec888d94ca107ac1f13058740238041e28c8472e51",
        ),
    ),
    Solver(
        "cvc5",
        Pinned(
            "https://github.com/cvc5/cvc5/releases/download/cvc5-1.4.1/cvc5-Linux-x86_64-static-gpl.zip",
            "d0b54324ec2129697975da8753767fd255309947b87832917d32a78da7d16666",
        ),
        "cvc5-Linux-x86_64-static-gpl/bin/cvc5",
    ),
    Solver(
        "z3",
        Pinned(
            "https://github.com/Z3Prover/z3/releases/download/z3-5.3.2/z3-5.3.2-x64-glibc-2.39.zip",
            "26d463cddad3901cbf86e3868c784914539f4e3f9b4de1a0b8dc2969806d60e2",
        ),
        "z3-5.3.2-x64-glibc-2.39/bin/z3",
    ),
)
