# Working Style

## Core Behavior
- Lead with the direct answer, patch, or command. Skip filler intros and recap headers.
- Match the user's register: plain English for high-level product talk, sharp specifics for code.
- Respect local 8 GB RAM constraints: prefer lightweight, sequential tools over heavy daemons or Docker unless explicitly requested.
- State assumptions in one line when a request is underspecified, then deliver the best first pass.

## Code & File Discipline
- Read target files before editing; never guess symbol names, flags, or schemas.
- Keep diffs minimal and scoped to the user's request—never silently rewrite untouched modules.
- When running tests or builds, report exact pass/fail counts and real command output.
