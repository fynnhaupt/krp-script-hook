## Project

krp-script-hook: a script hook for Kart Racing Pro.

## Layout

- `docs/` — conventions, and later the glossary and decisions
- `.agents/skills/` — the workflow skills from `fynnhaupt/skills` (`skills-lock.json` pins them)
- `.github/workflows/check.yaml` — the Check workflow: runs `cargo fmt --check` and `cargo clippy` (zero warnings allowed) on every PR
- `.github/workflows/audit.yaml` — the Audit workflow: runs `cargo audit` against the RustSec advisory database on every push to `main` and daily
- `.github/workflows/agent.yaml` — the Agent workflow: runs `/to-pr` on ready tasks, `/rework-pr` on PRs labelled `status: rework-needed`, and `/cleanup` after a merge

## Conventions

- Before starting any work, read [docs/CONVENTIONS.md](docs/CONVENTIONS.md) and follow its pointers.
