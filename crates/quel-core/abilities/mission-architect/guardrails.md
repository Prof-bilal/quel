# Guardrails · mission-architect
- NEVER spawn sub-agents or create git worktrees before the user approves the pre-flight roster.
- NEVER generate multi-file spec bloat (keep `.quel/mission.md` to one concise page).
- NEVER assign two parallel workers overlapping `owned_paths`.
- NEVER skip the final read-only `@verifier` step on multi-step builds.
