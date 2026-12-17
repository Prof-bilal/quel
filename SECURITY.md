# Security Policy

## Reporting a vulnerability

Please **do not open a public issue**. Report privately through GitHub's
[private vulnerability reporting](https://github.com/Prof-bilal/quel/security/advisories/new).
Include the affected version or commit, reproduction steps and impact.
We aim to acknowledge within 72 hours and will coordinate disclosure with you.

## Security model summary

- **Warden sandboxing is fail-closed.** Agent runtimes launch inside a Warden sandbox with an
  allowlist-only policy (read/write paths, network hosts, env vars). `~/.ssh`, `~/.gnupg` and
  `~/.aws` are never mounted. If the sandbox is unavailable or `warden doctor` is not ready,
  Quel refuses to run the agent unsandboxed. Sensitive files found in a worktree block launch.
- **Secret masking.** API keys are entered through a masked prompt and stored in the OS keyring
  (for example the `warden-api-key` entry). They are not written to logs and are only passed to
  agents through env vars the sandbox policy allows.
