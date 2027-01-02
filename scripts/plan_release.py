"""Map the exact mdref tag to the native archive builders."""

import json
import os
import tomllib
from pathlib import Path

TARGETS = {
    "aarch64-apple-darwin": "macos-latest",
    "x86_64-unknown-linux-gnu": "ubuntu-24.04",
    "aarch64-unknown-linux-gnu": "ubuntu-24.04-arm",
    "x86_64-pc-windows-msvc": "windows-latest",
}


def plan(version, tag):
    if tag != f"v{version}":
        raise ValueError(f"Expected v{version}, got {tag}")
    return [{"runner": runner, "target": target} for target, runner in TARGETS.items()]


if __name__ == "__main__":
    package = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))["package"]
    matrix = plan(package["version"], os.environ["RELEASE_VERSION"])
    Path(os.environ["RELEASE_PLAN"]).write_text(json.dumps(matrix), encoding="utf-8")
