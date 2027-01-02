"""Verify the immutable CI bundle before staging any files for signing."""

import hashlib
import json
import os
import shutil
from pathlib import Path

from plan_release import TARGETS
from release_archive import archive_name


def stage(bundle, output, tag, revision, checksum):
    manifest = (bundle / "manifest.json").read_bytes()
    if hashlib.sha256(manifest).hexdigest() != checksum:
        raise ValueError("Unexpected release manifest digest")

    # Only read paths derived from the project plan, never paths from the download.
    assets = [bundle / target / archive_name(target) for target in TARGETS]
    files = []
    for asset in assets:
        with asset.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        files.append({"path": asset.relative_to(bundle).as_posix(), "sha256": digest})
    if json.loads(manifest) != {"version": tag, "revision": revision, "artifacts": files}:
        raise ValueError("Release tag, commit, target set or archive digest mismatch")

    output.mkdir()
    for asset in assets:
        shutil.copyfile(asset, output / asset.name)
    with (output / "SHA256SUMS.txt").open("w", encoding="utf-8", newline="\n") as sums:
        # Preserve the published order of the tar.xz glob followed by the ZIP glob.
        for item in sorted(files, key=lambda item: (item["path"].endswith(".zip"), item["path"])):
            print(f"{item['sha256']}  {Path(item['path']).name}", file=sums)


if __name__ == "__main__":
    stage(Path("bundle"), Path("dist"), os.environ["RELEASE_VERSION"],
          os.environ["GITHUB_SHA"], os.environ["MANIFEST_SHA256"])
