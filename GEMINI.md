# Gemini CLI Context for cargo-allow

@./AGENTS.md
@./CLAUDE.md
@./docs/campaigns/cargo-allow-0.2.0.md

## Agent Operating Profile

- Single execution entrypoint is campaign controller #3768 (`docs/campaigns/cargo-allow-0.2.0.md`).
- After context changes, run `/memory reload`.
- To inspect active workspace skills, run `/skills reload` and `/skills list`.
- Follow the two distinct workspace skills in `.agents/skills/`:
  - `review-current-head`: [Directed review](.agents/skills/review-current-head/SKILL.md#directed-review) in the same active thread. Ask one question at a time and verify the answers against the current base, head, diff and evidence. State the actual reviewer relationship.
  - `cargo-allow-0.2-campaign`: Execution and orchestration for active campaign issues (#3770).
- Do not treat task narration, task completion, or a green latest workflow run as repository authority.
- Do not move, delete, or recreate `v0.2.0-rc.1` or perform another `rc.1` upload.
- Stop before root decisions, candidate freeze (#2501), external release authorization (#3760), and final publication execution (#2502).
