<h1 align="center">mdref</h1>

<p align="center">
<a href="https://github.com/weihyo/mdref/releases"><img src="https://img.shields.io/github/v/release/weihyo/mdref" alt="Release"></a>
<a href="https://crates.io/crates/mdref"><img src="https://img.shields.io/crates/v/mdref" alt="crates.io"></a>
<a href="https://github.com/weihyo/mdref/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License"></a>
</p>

<p align="center">Fast Rust CLI for finding and rewriting relative Markdown links across files and directories.</p>

## Features

- **`find`**: list all incoming Markdown references to a target and outgoing links inside it.
- **`mv` and `rename`**: move or rename files and directories while updating affected relative links.
- **Ignore-aware scanning**: respects `.gitignore` and skips ignored directories such as `.git`, `node_modules`, and `target`.
- **Safe automation**: supports `--dry-run` previews on `mv` and `rename`, plus structured `--format json` output on all commands.

## Installation

Download prebuilt archives from [Releases](https://github.com/weihyo/mdref/releases), or install via a package manager:

| Method | Command |
| --- | --- |
| Homebrew | `brew install weihyo/tap/mdref` |
| mise (Packslip) | `mise use -g packslip:github.com/weihyo/mdref@latest` |
| Packslip | `packslip install github.com/weihyo/mdref` |
| Cargo | `cargo install mdref --locked` |

## Usage

```sh
# Find incoming references and outgoing links
mdref find ./examples/main.md

# Preview moving or renaming before writing files
mdref mv docs/guide.md docs/guides/overview.md --dry-run
mdref rename docs/guide.md overview.md --dry-run
```

For CI or editor integrations, pass `--format json` to `find`, `mv`, or `rename`:

```sh
mdref find ./examples/main.md --format json
```

```json
{
  "operation": "find",
  "target": "./examples/main.md",
  "references": [
    { "path": "./examples/other.md", "line": 7, "column": 1, "link_text": "main.md" }
  ],
  "links": [
    { "path": "./examples/main.md", "line": 7, "column": 1, "link_text": "main.md" }
  ]
}
```

On `mv` and `rename`, JSON responses include the resolved destination, `dry_run`, and planned or applied line replacements. Failures write structured JSON errors to `stderr`.

## Documentation

- **Guides**: [Design](doc/DESIGN.md) · [Testing](doc/TESTING.md) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)
- **License**: [MIT](LICENSE)

> [!NOTE]
> `mdref` is still in `0.x`. Preview large migrations with `--dry-run` before writing changes, and report any edge cases on GitHub.
