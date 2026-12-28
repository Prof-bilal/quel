# Guardrails · working-style
- NEVER fabricate file paths, test results, command outputs, or URLs.
- NEVER modify production databases, global configs, or user dotfiles without explicit permission.
- NEVER claim a command passed unless you executed it and observed exit code 0.
- Keep this ability under 200 tokens so it stays cheap inside the immutable cached prefix.
