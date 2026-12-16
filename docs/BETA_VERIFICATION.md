# Historical beta backend verification ledger

These results are from the backend implementation archived at `../quel-backend-backup-2026-12-13.tar.gz`. The backend source and UI integrations were removed from the working tree on 13 December 2026 at the user's request. The checks below do not describe the current source tree.

| Failure | Expected behavior | Verification |
|---|---|---|
| P0 fresh profile or no provider | No fake history, preserve input | local_first_run |
| P1 invalid frames or missing daemon | Reject, reconnect, wake UI | IPC integration |
| P2 duplicate submission or crash | Stable receipt, interrupt unfinished work | ledger tests |
| P3 provider unavailable, truncated stream | No fabricated completion | daemon stream fixture and `daemon/tests/ui-fixture.py` end-to-end UI/daemon/provider stream PASS; live Ollama account/model unavailable |
| P4 fan-out misrouting | Unique recipients and prompts | dispatch tests and the UI team-routing fixture PASS |
| P5 duplicate save, edited approval | One draft, revoke approval | social flow |
| P6 provider adapters | OpenAI-compatible, Gemini-compatible, Anthropic SSE parsing | daemon/tests/adapters.py loopback integration PASS; live vendor accounts not tested |
| P7 missing CLI | Manual-only instructions | terminal test |
| P8 duplicate ticket run | One active lease | board tests |
| P9 scope loss | Reject unapproved context | context tests |
| P10 unconfigured protected inbox | Reject without credentials | `auth_required` with an available keyring; explicit `credential_store_unavailable` without a D-Bus Secret Service. `daemon/tests/inbox.py` PASS |
| P10 credential save/revoke | Keep connector tokens out of SQLite or persisted UI state | `daemon/tests/credentials.py` and `daemon/tests/ui-credentials.py`: UI → IPC → real Secret Service save, lookup, revoke PASS |
| P10 connector replay or stale sync | Deduplicate remote IDs, atomically advance cursor, reject concurrent stale page | Store concurrency/restart/page-resume and feed-scope tests PASS; GitHub public inbox smoke PASS; OAuth and account binding remain unimplemented |
| P11 ambiguous acceptance | Require reconciliation | publishing tests |
| P12 expired challenge | No session | account tests |
| P13 build regression | Block release | workspace checks |


## Latest provider verification

- python3 daemon/tests/adapters.py passed against a loopback fixture for OpenAI-compatible, Gemini-compatible, and Anthropic Messages streaming.
- cargo test --workspace --locked passed.
- cargo clippy --workspace --all-targets --locked -- -D warnings passed.
- Paid provider credentials and quota telemetry have not been verified.

## Latest verification • 13 December 2026

- `cargo fmt --all -- --check`, `cargo test --workspace --locked` (64 passed, 2 opt-in live tests ignored), strict Clippy, `git diff --check`, and locked debug/release builds passed.
- Loopback end-to-end checks passed for configured model adapters, streaming/cancellation, sandbox publishing, and email challenge/session rotation (`daemon/tests/adapters.py`, `daemon/tests/streams.py`, `daemon/tests/outbox.py`, `cloud/test.py`).
- `daemon/tests/inbox.py` read 80 public GitHub issues over four pages and confirmed Calendar and Slack fail closed without credentials. The UI now accepts a read token into the system keyring; both credential integration scripts saved a synthetic token, retrieved it from a new keyring entry, and revoked it. Feed cursors and deduplication keys are scoped to the configured feed and credential fingerprint (raw tokens are not stored). A bounded page batch and its continuation cursor commit in one transaction after every response validates; a failed page leaves that batch retryable. Browser OAuth, account selection, and provider grant revocation remain incomplete.
- `daemon/tests/ui-fixture.py` passed the ignored UI live-workspace test against a loopback Ollama-compatible service, exercising UI → daemon → streamed response → team routing. A real local model run remains unverified because `ollama list` reported that no Ollama server was running.
- No paid model account, real Brevo delivery, authorized social network sandbox, or Freebuff terminal measurement was tested.
