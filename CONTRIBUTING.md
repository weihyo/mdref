# Contributing to mdref

Thank you for considering contributing to mdref!

## Release

Prepare releases on a task branch and merge them through a PR before tagging `main`:

1. Review `## Unreleased` in [CHANGELOG.md](./CHANGELOG.md) against the previous release tag so all user-visible changes are present and follow [the changelog rules](./.agents/skills/contribute/references/changelog.md).
2. Update `[package].version` in [Cargo.toml](./Cargo.toml) to the bare SemVer version (e.g. `1.2.3` or `1.2.3-rc.1`), refresh [Cargo.lock](./Cargo.lock) offline with `cargo update --offline --package mdref`, and promote `## Unreleased` in [CHANGELOG.md](./CHANGELOG.md) into `## [<version>] - <date>` (keeping `## Unreleased` at the top).
3. Run `mise run verify` and `hk check --all` (and optionally `./scripts/record_build_size.sh` and `./scripts/bench.sh quick`).
4. Commit as `Release v<version>`, open a PR, and rebase-merge after the required CI checks pass.
5. Once `main` CI succeeds on the merged commit, create and push an annotated `v<version>` tag on that merged commit. Git tags use a lowercase `v` (e.g. `v1.2.3` or `v1.2.3-rc.1`), while Cargo, crates.io, and changelog headings use the bare version.

The tagged [release workflow](./.github/workflows/release.yml) verifies full 3-OS CI coverage for the release tree via `release-verify.yml@v2`, builds all four target archives, publishes the GitHub Release via an idempotent draft with `SHA256SUMS.txt` and a signed Packslip bundle (`packslip.sigstore.json`), and then publishes the stable crate to crates.io. Prerelease tags skip crates.io. Both the GitHub Release upload and crates.io publication are idempotent on rerun: if a step fails after partial publication, rerun the same tagged workflow rather than moving a published tag.

### One-time Trusted Publishing setup

1. In GitHub Settings → Environments, create `crates-io`. Allow tags matching `v[0-9]*.[0-9]*.[0-9]*`, not branches. Retain the old `[0-9]*.[0-9]*.[0-9]*` tag rule for reruns of historical releases.
2. In [mdref’s crates.io settings](https://crates.io/crates/mdref/settings), add a GitHub Trusted Publisher: owner `weihyo`, repository `mdref`, workflow filename `release.yml`, environment `crates-io`.
3. Merge the workflow before tagging the release. No stored crates.io token is needed.

## Repository checks

Install [mise](https://mise.jdx.dev/) (CI uses 2027.1.0), rustup and Bash (Git Bash on Windows). Linux tests and release packaging also need Python 3.11 or later. Review and trust the project configuration with `mise trust`, then run `mise run setup` to activate the toolchain pinned in `rust-toolchain.toml`. Run `mise tasks` to list tasks. Native Cargo commands remain available.

Install uv, then run `./scripts/init.sh` to install the development tools and the hk pre-commit hook. If this checkout still has a prek hook, run `prek uninstall --hook-type pre-commit` before setup. With hk and uv already installed, `hk install` is sufficient.

Run `hk check --all` for read-only file checks. If the hook fixes a file, review and stage the fix before retrying the commit. The Rust checks and tests below remain separate.

[CI](.github/workflows/ci.yml) calls the pinned shared mise workflow. Actions lint runs once. Linux runs `check` and `test` before a full plan continues on macOS and Windows. Code PRs, changes to mise inputs, `Cargo.lock` or `rust-toolchain.toml`, manual dispatches and weekly schedules get full coverage. Eligible documentation PRs and other pushes to `main` stop after Linux. The required check is `CI`.

[Release rehearsals](.github/workflows/release-rehearsal.yml) run on PRs changing the release workflows, tasks or packaging scripts. The same read-only workflow builds four archives with fat LTO. The consumer checks the manifest digest, revision, version, archive set and each file digest before preparing `SHA256SUMS.txt`. Only the tag workflow can sign and publish.

To rehearse one native target locally, run the following from the repository root with `python` on PATH. Use a target listed in the resulting plan.

```bash
export RELEASE_DIR="$(mktemp -d)"
export RELEASE_PLAN="$(mktemp)"
export RELEASE_VERSION="v$(python -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')"
export RELEASE_TARGET="$(rustc -vV | sed -n 's/^host: //p')"
mise run release:plan
mise run build:release
mise run release:package
mise run release:verify
```

## Code Style

- Follow [Clean Code](https://www.oreilly.com/library/view/clean-code-a/9780136083238/) principles
- Keep code simple (KISS) and avoid repetition (DRY)
- Use `thiserror` to define error types
- Use the pinned stable toolchain's default rustfmt rules. Run `cargo fmt --all` to format Rust code or `cargo fmt --all --check` to check without modifying it.
- Before committing, run the quality checks followed by the tests:

   ```bash
   mise run verify  # mise run check, then mise run test
   ```

## Testing

See the [Testing Documentation](./doc/TESTING.md) for guidelines on writing and running tests.

## Benchmarks

```bash
cargo bench                 # full benchmark suite
./scripts/bench.sh quick    # quick smoke test
```

## Submitting Changes

Read [mdref’s contribution policy](AGENTS.md#contributions) and follow [contribute](.agents/skills/contribute/SKILL.md) for branches, commits, PRs and rebase merges. If you know what to change, submit a PR using the [template](.github/PULL_REQUEST_TEMPLATE.md) without opening an Issue first. Link any existing Issue in the PR description.

## Reporting Issues

To report a problem for later work or discuss a proposal, use a matching [Issue form](.github/ISSUE_TEMPLATE/) when one applies, or open a blank Issue. Check for an existing report first.

Thank you for your contribution!
