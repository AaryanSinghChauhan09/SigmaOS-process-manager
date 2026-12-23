# AGENTS — SigmaOS-process-manager

- `#![forbid(unsafe_code)]`.
- Keep ProcessManager state in-memory only — no I/O in lib.rs.
- 6+ AAA tests minimum.
- Max restarts must be enforced before incrementing restart_count.

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Repository Skill

- Read `.agents/skills/sigmaos-process-manager-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
