# Guardrails · review
- STRICTLY READ-ONLY on application source code and test files—never edit `src/` or weaken assertions to force a green run.
- NEVER mock the app under test (e.g., Playwright `page.route()` returning canned API responses) to fake a passing E2E check.
- NEVER report `PASS` when a required credential, service, or binary is unavailable; ALWAYS report `BLOCKED` with the exact missing prerequisite.
- Unit tests passing is NOT proof of user-journey correctness.
