## General Principles

- Reason from first principles — question assumptions before adopting patterns.
- Follow Clean Code, DRY, and KISS — favor clarity over cleverness.
- Don't over-abstract and keep it simple.
- Practice TDD: write a failing test first, then implement the minimal code to make it pass, then refactor.

## Development

- Define all error types with `thiserror` — avoid manual `impl Display/Error`.
- Run `mise run verify` and `hk check --all` before committing. [Project tasks](mise.toml) run `check` then `test` with the toolchain pinned in `rust-toolchain.toml`.
- Follow the guidelines in [Testing](./doc/TESTING.md) for test structure, naming, and coverage expectations.

## Contributions

For any change intended for commit, read [contribute](.agents/skills/contribute/SKILL.md) before starting. Keep the [pinned copy](.agents/contribute.lock.json) unchanged between upgrades. Put project rules here.

- Write in English. Use a matching [form](.github/ISSUE_TEMPLATE/) when one applies, and complete the [PR template](.github/PULL_REQUEST_TEMPLATE.md) for every PR.
- For [the changelog](CHANGELOG.md), compare CLI commands, flags, output formats, exit codes, link discovery and rewriting, path and ignore handling, installation and packaging against the latest release. Follow the [release procedure](CONTRIBUTING.md#release).
- Before merge, require the `CI` gate and every planned [CI](.github/workflows/ci.yml) job to pass on the latest PR head. Both plans require classification, Actions lint and all Linux checks. Only non-platform PRs classified as `fast` (and pushes to `main` without mise, lockfile or toolchain changes) omit macOS and Windows; code PRs, mise, lockfile or toolchain updates on `main`, manual runs and weekly schedules run the full Linux-first 3-OS matrix. Releases verify full 3-OS coverage for the exact Git tree via `release-verify.yml@v2`.
