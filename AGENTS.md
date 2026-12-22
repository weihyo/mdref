## General Principles

- Reason from first principles — question assumptions before adopting patterns.
- Follow Clean Code, DRY, and KISS — favor clarity over cleverness.
- Don't over-abstract and keep it simple.
- Practice TDD: write a failing test first, then implement the minimal code to make it pass, then refactor.

## Development

- Define all error types with `thiserror` — avoid manual `impl Display/Error`.
- Run `make check`, `make test` and `hk check --all` before committing. The Rust checks and tests delegate to `scripts/ci.sh`.
- Follow the guidelines in [Testing](./doc/TESTING.md) for test structure, naming, and coverage expectations.

## Contributions

For any change intended for commit, read [contribution-flow](.agents/skills/contribution-flow/SKILL.md) before starting. Keep the [pinned copy](.agents/contribution-flow.lock.json) unchanged between upgrades. Put project rules here.

- Target `main` by default. Write in English. Open or reuse an Issue using the matching [form](.github/ISSUE_TEMPLATE/) before branching. Skip only for trivial changes (typo or comment fixes, dependency bumps, pure `cargo fmt` output or CI tweaks) or at the user's explicit request. Explain any exception in the PR.
- Use `Refs #<issue>` in the commit and `Closes #<issue>` in the mandatory [PR template](.github/PULL_REQUEST_TEMPLATE.md) when linked.
- For [the changelog](CHANGELOG.md), compare CLI commands, flags, output formats, exit codes, link discovery and rewriting, path and ignore handling, installation and packaging against the latest release. Follow the [release procedure](CONTRIBUTING.md#release).
- Before merge, require every [CI](.github/workflows/ci.yml) job to pass on the latest PR head, including `Lint GitHub Actions` and the full Rust matrix on Ubuntu, macOS and Windows.
