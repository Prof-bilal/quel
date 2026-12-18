# Security Policy

## Reporting a vulnerability

Please **do not open a public issue** for a security vulnerability.

Use GitHub's [private vulnerability reporting](https://github.com/Prof-bilal/quel/security/advisories/new). Include:

- The affected release, branch, or commit.
- Your operating system and terminal environment.
- Clear reproduction steps.
- Impact and any proof of concept.
- Relevant logs with tokens, keys, and personal data removed.

We aim to acknowledge reports within 72 hours. We will confirm the issue, agree on a fix timeline, and coordinate disclosure with you.

## Supported versions

Quel is an early preview at version `0.1.x`. Security fixes target the latest development branch and the latest published commit. Older commits are not supported.

## Security model

### Warden sandbox

Agent CLI turns are **fail-closed** by default:

- If Warden is missing, `warden doctor` is not ready, or policy generation fails, Quel refuses to run the agent.
- Unsandboxed host execution is available only with explicit opt-in: `--allow-unsandboxed` or `QUEL_ALLOW_UNSANDBOXED=1`. The UI shows a warning when this is active.
- Each bot gets a generated Warden policy with a narrow worktree, write paths, shell permission, environment allowlist, memory limit, and 3600-second default timeout.
- Read-only roles and Plan mode do not receive write paths or shell access.
- Worktrees are scanned for sensitive files before launch. Sensitive filenames, parent-directory traversal, and symlinks to sensitive targets are blocked.
- Warden never mounts host secret directories such as `~/.ssh`, `~/.gnupg`, or `~/.aws`. Existing secret files in readable worktrees are masked.
- Network egress is allowlisted. The default `Dev` mode allows package registries, VCS hosts, and common AI/media hosts while keeping filesystem and secret isolation strict. The opt-in `Strict` mode allows only the active runtime's hosts and explicit workspace overrides. Loopback and local addresses are blocked.
- Workspace host overrides are validated as plain DNS hostnames and persisted per workspace.

Warden itself is a separate project: [Prof-bilal/Warden](https://github.com/Prof-bilal/Warden). Its `warden doctor` command should report ready before live agent turns are used.

### Secrets and API keys

- Provider API keys are entered through masked prompts.
- Keys are stored in the OS keychain through `KeychainSecretStore` using the `keyring` crate and zeroizing string buffers.
- If the OS keychain is unavailable, Quel can use a RAM-only session store. Keys are not written to plaintext database rows or log files.
- Secrets are not passed to agents unless the active sandbox policy allows the environment variable.
- Sanitized logs and UI errors should not include API keys. Redaction helpers exist for common token formats, but users should still remove secrets before sharing logs in an issue.

### Local data

- Workspace state is stored in SQLite WAL at `$XDG_DATA_HOME/quel/quel.db` (usually `~/.local/share/quel/quel.db`).
- Quel creates the data directory with mode `0700` and the database with mode `0600`.
- Chat messages, artifacts, approvals, bot configuration, and settings are stored locally. Review and clean the database before sharing a machine or backup.
- Quel does not include telemetry or a required cloud control plane. Calls go only to providers and runtimes that you configure.

### Outbound actions and approvals

- Mutating actions can require inline approval depending on the permission mode and bot policy.
- Approval cards show the action, command or path, and diff preview where available.
- Warden egress blocks can be resolved once, allowed for a workspace/thread, or kept blocked.
- Do not approve commands or diffs you do not understand. Auto-Accept Edits and Full Access are explicit user choices.

## Out of scope

The following are usually outside Quel's own security boundary, but report them if Quel's integration makes the risk worse:

- Vulnerabilities in third-party CLI agents, model providers, or local model servers.
- Compromised API keys or accounts outside Quel's keychain storage.
- Malicious prompts or model output that you explicitly execute after approving them.

## Disclosure

Please give us reasonable time to fix and release a patch before public disclosure. We will credit reporters who want credit once a fix is available.
