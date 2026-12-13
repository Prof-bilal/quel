# Private Arena — task-driven model benchmark

> Decision: do **not** copy the public "free arena" model. Build a private, BYOK/local arena driven by a task chat bar inside the existing **Lab** tab. The user's prompt is the input, the user's keys/models are the compute, and the user's own vote is the score.

## 1. Why the public arena is "free"

Public arenas (LMArena and clones) are provider-subsidised: labs give away inference to collect human-preference data, and your prompts/ratings are the payment. That trade is fine for them, wrong for Quel:

- Quel's promise is local-first, pay-once, no data business.
- A public leaderboard answers "which model is popular overall", not "which model is best for *my* release notes task at *my* budget".
- Free tiers usually retain or train on prompts; a privacy product cannot silently send work there.

Replacement, not imitation: **Private Arena** — same A/B UX, no subsidy, no ranking of models by strangers. Optional later: an explicit "share anonymised result" button.

## 2. How a run works (with a real backend)

User flow, all inside the Lab tab:

1. Type a task in the Arena chat bar, or pick one from Team chat / a ticket / a `.qlesson` run.
2. Pick 2–4 contestants: provider + model + key (BYOK), or a local endpoint (Ollama / llama.cpp).
3. See an estimate and a hard cap (`≤ $0.12 this run`) before pressing **Run**.
4. Columns stream in parallel with identical prompt, parameters and optional attached context.
5. On completion: vote (`A better` / `B better` / `Tie` / `Both bad`), names reveal, metrics footer.
6. The vote becomes a local leaderboard row and, on `Both bad` / override, a Taste rule.

Backend contract (extend the frozen boundary in `ui/src/state.rs:387`, never call providers from widgets):

```text
arena.create  { task, contestants[], context, params, budget_cap, blind }
arena.start   -> run_id
event delta   { run_id, contestant, text }
event done    { run_id, contestant, usage, metrics, output_ref }
event failed  { run_id, contestant, kind, retryable }
arena.cancel  { run_id, contestant? }
arena.vote    { run_id, winner | tie | both_bad, rubric? }
```

Rules for `queld`:

- Keys come from the local vault; never logged, never included in run history.
- Max 3 remote contestants in parallel on 8 GB; local models serialise (one at a time) to avoid RAM spikes.
- One contestant failing must not fail the others; show `failed · retryable`.
- Pre-flight estimate from prompt tokens × list price; stop the run if the cap would be exceeded.
- Log only: prompt hash, model ids, usage, cost, latency. Outputs stay local.

## 3. What can honestly be measured

| Metric | Source | Caveat to show in UI |
|---|---|---|
| Cost | Provider `usage.cost` (OpenRouter) or tokens × local price table (Anthropic/OpenAI) | BYOK: billed to the user's own account |
| Tokens in/out | Provider usage block | — |
| Cache | `cached_tokens` / `cache_write_tokens` (OpenRouter), `cache_read_input_tokens` / `cache_creation_input_tokens` (Anthropic) | First run is cold; label warm vs cold |
| Time | Client wall clock + time-to-first-token from the stream | Network-dependent, not a model benchmark |
| Peak RAM | Local contestants only, from the process cgroup | Remote RAM is **not observable** — show "—", never estimate |
| Quality | The user's vote / optional rubric | Small samples are noisy; show vote count |

OpenRouter returns cost, cached tokens and an `is_byok` flag on every response, and supports provider keys with the account's data policies still applied ([usage docs](https://openrouter.ai/docs/use-cases/usage-accounting), [BYOK docs](https://openrouter.ai/docs/guides/overview/auth/byok)). Anthropic reports `cache_read_input_tokens` / `cache_creation_input_tokens` and charges cache reads at a fraction of base input ([prompt caching docs](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)).

Anti-cheat for fair runs: identical system prompt, temperature, max tokens; no hidden per-model instructions; warm the prompt cache once and mark it; randomise column order; keep names hidden until the vote.

## 4. Scoring

- Pairwise votes → local Bradley–Terry / Elo per task category ("release notes", "research", "code review").
- Show `n votes` next to every score; hide the leaderboard below ~10 votes instead of pretending.
- Never publish a global ranking from one user's votes; the value is *your* tasks.
- Winner can later be promoted to a `.qlesson` compile step (Lab → AgentTube), closing the loop the product already promises.
- `Both bad` writes a Taste rule (`state.taste.learn`), so the arena teaches the twin.

## 5. UI in the current overlay

Inside the existing 1110 px Lab panel, above the three cards:

```text
[ Task: "Draft release notes for v0.4"                    ] [ Run ]
[✓ Claude 4.6 $0.38] [✓ DeepSeek+.qlesson $0.04] [✓ Local Qwen $0]
Blind  ·  est ≤ $0.42  ·  cap $0.50            Production: DeepSeek+.qlesson
```

- Cards gain an output area (scrollable), a per-card stop, and a footer with tokens/cache/time/cost.
- After the run: vote row, then reveal names and the metric bars already implemented.
- Left of the task bar: last 5 runs (task, date, cost) so a run can be reopened or replayed.
- `Arena | Rater | Security` sub-tabs stay as planned; this is the Arena sub-mode.

## 6. Build order

1. **UI mock (now):** task bar, 2 contestants, fake streaming, vote + reveal, cost estimate. No new deps.
2. **Backend seam:** `arena.*` messages on the existing `Backend` boundary, mock implementation; UI never learns providers.
3. **First real adapter:** OpenRouter (single key, chat completions, `usage.cost`); then Anthropic direct; then Ollama local (RAM via cgroup).
4. **Leaderboard:** local Bradley–Terry table + `Both bad` → Taste rule.
5. **Promotion:** winner → `.qlesson` candidate in AgentTube.

## 7. Risks / kill criteria

- **Cost shock:** N contestants multiplies spend — cap is mandatory; show estimate before Run.
- **Noise:** 3 votes prove nothing — always display `n`.
- **Unfair winners:** cold cache and different latency penalise models — warmup + label.
- **ToS:** benchmarking through a provider is normal API use; do not scrape or resell outputs.
- **"Free" temptation:** if a free model is offered, badge it `free · may train on your data`; never enable silently.
- Kill the leaderboard if users ignore it after 20 runs; keep the task-bar + vote loop, which is the real value.
