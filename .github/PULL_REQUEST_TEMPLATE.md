<!--
PR title follows the commit rules in .agents/skills/contribution-flow/SKILL.md:
imperative observable outcome, no Conventional Commits type: prefix, ~70 chars max.
Example: Resolve nested relative references on Windows
-->

## Summary

<!-- One or two sentences explaining what this PR does and why. -->

## Linked Issue

Closes #

<!-- If the Issue policy in AGENTS.md permits skipping, replace the closing reference with the reason. -->

## Changes

<!-- List the concrete changes here. -->

## Testing

<!-- How did you verify the change? Commands, manual steps, etc. -->

- [ ] `make check`, `make test`, and `hk check --all` pass locally
- [ ] New / updated tests cover the change

## Self-Check

- [ ] PR title describes the observable outcome and follows repository commit rules
- [ ] Branch is rebased onto the latest commit of the PR target branch and intermediate commits are squashed into clean, atomic commit(s) before merge
- [ ] Errors defined with `thiserror` (no manual `impl Display/Error`)
- [ ] `CHANGELOG.md` updated under `## Unreleased` for user-visible changes (or N/A)
- [ ] No unrelated changes mixed in
