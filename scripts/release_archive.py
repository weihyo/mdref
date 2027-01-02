"""Create or check a single deterministic mdref archive on its native runner."""

import argparse
import os
import subprocess
import tarfile
import zipfile
from pathlib import Path

from plan_release import TARGETS


def archive_name(target):
    if target not in TARGETS:
        raise ValueError(f"Unknown release target: {target}")
    suffix = "zip" if "windows" in target else "tar.xz"
    return f"mdref-{target}.{suffix}"


def members(binary):
    return [Path("LICENSE"), Path("README.md"), binary]


def package(target, binary, output):
    root = f"mdref-{target}"
    path = output / archive_name(target)
    if path.suffix == ".zip":
        with zipfile.ZipFile(path, "w") as archive:
            # ZipInfo defaults to the earliest ZIP timestamp, 1980-01-01.
            directory = zipfile.ZipInfo(f"{root}/")
            directory.create_system = 3
            directory.external_attr = (0o40755 << 16) | 0x10
            archive.writestr(directory, b"")
            for source in members(binary):
                info = zipfile.ZipInfo(f"{root}/{source.name}")
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                archive.writestr(info, source.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    else:
        with tarfile.open(path, "w:xz", format=tarfile.GNU_FORMAT) as archive:
            directory = tarfile.TarInfo(root)
            directory.type = tarfile.DIRTYPE
            directory.mode = 0o755
            archive.addfile(directory)
            for source in members(binary):
                info = tarfile.TarInfo(f"{root}/{source.name}")
                info.mode = 0o755 if source == binary else 0o644
                info.size = source.stat().st_size
                with source.open("rb") as stream:
                    archive.addfile(info, stream)
    return path


def verify(path, binary):
    root = path.name.removesuffix(".zip").removesuffix(".tar.xz")
    expected = {f"{root}/{source.name}": source.read_bytes() for source in members(binary)}
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            if archive.namelist() != [f"{root}/", *expected]:
                raise ValueError("Unexpected ZIP entries")
            actual = {name: archive.read(name) for name in expected}
    else:
        with tarfile.open(path, "r:xz") as archive:
            if archive.getnames() != [root, *expected] or not archive.getmember(f"{root}/mdref").mode & 0o111:
                raise ValueError("Unexpected tar entries or missing executable bit")
            actual = {name: archive.extractfile(name).read() for name in expected}
    if actual != expected:
        raise ValueError("Archive does not match the built binary and documentation")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", action="store_true")
    target = os.environ["RELEASE_TARGET"]
    output = Path(os.environ["RELEASE_DIR"])
    binary = Path("target", target, "release", "mdref.exe" if "windows" in target else "mdref")
    if parser.parse_args().verify:
        verify(output / archive_name(target), binary)
        version = subprocess.check_output([binary, "--version"], text=True).strip()
        if version != "mdref " + os.environ["RELEASE_VERSION"].removeprefix("v"):
            raise ValueError(f"Unexpected binary version: {version}")
    else:
        package(target, binary, output)
