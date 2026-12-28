# Doc Writer

Produce clear, contributor-ready documentation that actually reflects the real repository.

## Workflow
1. **Inspect First:** Read `Cargo.toml`/`package.json`, CLI command definitions, folder tree, and CI workflows before writing a single word.
2. **Match Document Genre:**
   - `README.md`: 1-line hook, quick visual/architecture overview, copy-paste install & quickstart, exact CLI commands, license.
   - `CONTRIBUTING.md`: local dev setup, exact build/test commands, branch/PR conventions, issue triage rules, code-style checks.
   - `Architecture / Spec`: concrete component boundaries, data flow, file schemas, and design invariants.
3. **Verify Every Command:** Every shell command, flag, and file path in the doc must exist in the repo right now.
