# Contributing to mdref

Thank you for considering contributing to mdref!

## Release

Prepare releases on a task branch and merge them through a PR before tagging `main`:

1. Review `## Unreleased` in [CHANGELOG.md](./CHANGELOG.md) against the previous release tag so all user-visible changes are present and follow [the changelog rules](./.agents/skills/contribute/references/changelog.md).
2. Update `[package].version` in [Cargo.toml](./Cargo.toml) to the bare SemVer version (e.g. `1.2.3` or `1.2.3-rc.1`), refresh [Cargo.lock](./Cargo.lock) offline with `cargo update --offline --package mdref`, and promote `## Unreleased` in [CHANGELOG.md](./CHANGELOG.md) into `## [<version>] - <date>` (keeping `## Unreleased` at the top).
3. Run `make check`, `make test`, and `hk check --all` (and optionally `./scripts/record_build_size.sh` and `./scripts/bench.sh quick`).
4. Commit as `Release v<version>`, open a PR, and rebase-merge after the required CI checks pass.
5. Once `main` CI succeeds on the merged commit, create and push an annotated `v<version>` tag on that merged commit. Git tags use a lowercase `v` (e.g. `v1.2.3` or `v1.2.3-rc.1`), while Cargo, crates.io, and changelog headings use the bare version.

The tagged [release workflow](./.github/workflows/release.yml) verifies full 3-OS CI coverage for the release tree via `release-verify.yml@v2`, builds all four target archives, publishes the GitHub Release via an idempotent draft with `SHA256SUMS.txt` and a signed Packslip bundle (`packslip.sigstore.json`), and then publishes the stable crate to crates.io. Prerelease tags skip crates.io. Both the GitHub Release upload and crates.io publication are idempotent on rerun: if a step fails after partial publication, rerun the same tagged workflow rather than moving a published tag.

### One-time Trusted Publishing setup

1. In GitHub Settings → Environments, create `crates-io`. Allow tags matching `v[0-9]*.[0-9]*.[0-9]*`, not branches. Retain the old `[0-9]*.[0-9]*.[0-9]*` tag rule for reruns of historical releases.
2. In [mdref’s crates.io settings](https://crates.io/crates/mdref/settings), add a GitHub Trusted Publisher: owner `weihyo`, repository `mdref`, workflow filename `release.yml`, environment `crates-io`.
3. Merge the workflow before tagging the release. No stored crates.io token is needed.

## Repository checks

Install uv, then run `./scripts/init.sh` to install the development tools and the hk pre-commit hook. If this checkout still has a prek hook, run `prek uninstall --hook-type pre-commit` before setup. With hk and uv already installed, `hk install` is sufficient.

Run `hk check --all` for read-only file checks. If the hook fixes a file, review and stage the fix before retrying the commit. The Rust checks and tests below remain separate.

[CI](.github/workflows/ci.yml) uses `weihyo/workflows` `@v2`: it always runs Actions lint and all Linux checks first. Non-platform PRs classified as `fast` and lockfile-free pushes to `main` stop after Linux; code PRs, lockfile updates on `main`, manual dispatches and weekly schedules run macOS and Windows after Linux succeeds. A cancelled or skipped job does not count as a pass.

## Code Style

- Follow [Clean Code](https://www.oreilly.com/library/view/clean-code-a/9780136083238/) principles
- Keep code simple (KISS) and avoid repetition (DRY)
- Use `thiserror` to define error types
- Use the pinned stable toolchain's default rustfmt rules. Run `cargo fmt --all` to format Rust code or `cargo fmt --all --check` to check without modifying it.
- Before committing code, run the read-only verification and test targets:

   ```bash
   make check
   make test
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
