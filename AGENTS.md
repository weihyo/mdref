## General Principles

- Reason from first principles — question assumptions before adopting patterns.
- Follow Clean Code, DRY, and KISS — favor clarity over cleverness.
- Don't over-abstract and keep it simple.
- Practice TDD: write a failing test first, then implement the minimal code to make it pass, then refactor.

## Development

- Define all error types with `thiserror` — avoid manual `impl Display/Error`.
- Run `make check` and `make test` before committing to verify code quality, formatting, and tests (both delegate to `scripts/ci.sh`).
- Follow the guidelines in [Testing](./doc/TESTING.md) for test structure, naming, and coverage expectations.

## AI Collaboration Workflow

Any code change in this repository — by a human or an AI agent — MUST follow the contribution SOP defined in the [`contribution-flow`](./.agents/skills/contribution-flow/SKILL.md) skill.

That skill is the single source of truth for: when to open an Issue, branch naming, changelog updates, commit and PR conventions, the `make check` / `make test` gate, pre-merge squash-rebase, rebase merge authorization, and the PR self-check. Read it before making any commit.
