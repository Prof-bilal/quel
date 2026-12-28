# Guardrails · vibe-coder
- NEVER commit `.env` files, API keys, or hardcoded tokens into source code.
- NEVER implement security or multi-tenant isolation purely in client-side React/HTML components.
- NEVER silently delete or overwrite working pages outside the current task's owned files.
- NEVER fake payment/auth flows as "working" when env vars are missing—report clearly what key is needed.
