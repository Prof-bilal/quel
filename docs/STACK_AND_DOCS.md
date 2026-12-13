# Stack & Docs

## What problem does this solve?

A developer asks Builder for a login page. Which component library should it use? Which fields does the server accept? Should it install a new package? A link alone leaves those decisions open. Quel pairs references with the user's instructions, scope and version, then shows what a particular task will receive.

**Status** — The Rust frontend stores choices and prepares task context locally. It does not fetch pages, interpret remote code, verify versions, call a live model or enforce constraints on generated code. The user can copy the task and instructions into a coding tool today.

## A first project

1. Open **Mind & Taste → Stack & Docs** or **Docs Vault** on the dashboard. Choose **+ New project**, enter a name and select **Create project**. Projects are manual profiles. Choosing one affects future tasks across this running app.
2. Choose **Add source**, paste a public URL, or enter `/pin https://ui.shadcn.com/docs` in the library search or dashboard command palette. Check the suggested category. A URL label such as “Rust docs” comes from its address alone.
3. Add the library name, version, and an instruction or short example. A named instruction can stand alone without a URL. Choose the project or Global, then save.
4. Enter a task in **Agent context**. Inspect the exact instruction block, then choose **Copy task & context** to use it elsewhere. Nothing is sent by copying.
5. Try the same task in Builder. Expand **Task activity · Stack attached** to audit the saved instructions. Changes to the library affect future tasks. Old chat history retains earlier context.

### Example for a web project

| Category | Choice | Policy | Guidance |
| --- | --- | --- | --- |
| UI library | [shadcn/ui](https://ui.shadcn.com/docs) | Prefer | Use the existing Button and Form components. Reuse project theme tokens. |
| Design | Login screen reference | Reference | Keep the form one column wide. Include idle, error and submitting states. |
| Backend | Project OpenAPI contract | Require | Use the login operation defined in the project schema. Ask for the schema if missing. |
| Database | Migration guide | Require | Keep schema edits in migrations and include a rollback plan. |
| General | Dependency policy | Avoid | Avoid adding a second component library without approval. |

“Build a login form and API” selects the first three rows and the general policy. A migration task selects the database guidance and general policy. A native Rust project could instead specify egui with a version from Cargo.lock and a link to the matching docs.rs release.

## How selection works in the preview

- Active sources in the selected project and Global are eligible. A project entry takes precedence over a global entry of the same category and name. Pausing the project entry makes its global counterpart eligible again.
- General and **Include in every task** apply to all nonempty tasks in scope. Other entries match the source name or category keywords. UI and design share interface keywords. Full-stack requests match every category. This is a small English keyword matcher and can miss paraphrases. Use the preview before relying on it.
- Project entries appear before global entries. Within each group Require and Avoid come first. Require asks the agent to use that choice or request clarification. Prefer allows compatible alternatives. Reference gives an example. Avoid advises against introducing the choice. These labels express intent. Contradictory entries with different names can both appear.
- Team, direct and mascot quick chats use the same request path. Internal channel replies also receive the selected context. External bridges and manual channel messages do not. Agent mentions come from the user's message alone.
- The ticket editor previews matches against the title, objective and acceptance criteria. It does not dispatch work. Use counts track local task attachments, once per source per request. Previews and clipboard copies do not increment them. They are not evidence of model compliance or cost savings.
- Entries persist with the existing local UI state. The frontend stores text in plain JSON. Keep credentials, signed URLs and sensitive material out of notes and URLs. Removing a source does not erase chat history or clipboard contents. Separate app processes do not synchronize live.

## Research and product decisions

| Primary source | Finding | Decision for Quel |
| --- | --- | --- |
| [OpenAI agent instructions](https://developers.openai.com/codex/guides/agents-md/) and [GitHub repository instructions](https://docs.github.com/en/copilot/how-tos/copilot-on-github/customize-copilot/add-custom-instructions/add-repository-instructions) | Coding tools support instructions at different levels of specificity. | Offer global defaults and project choices now. Resolve path-specific instructions against the actual working tree in the backend. |
| [Context7 overview](https://context7.com/docs/overview) and [Cargo dependency resolution](https://doc.rust-lang.org/cargo/guide/cargo-toml-vs-cargo-lock.html) | Documentation can target a version. The resolved dependency revision is available in the lockfile. | Store desired version separately from the future detected version. Flag conflicts before generating a patch. |
| [shadcn registry schema](https://ui.shadcn.com/docs/registry/registry-item-json) | Components can declare files, package dependencies and other registry entries. | A component reference should not authorize dependency installation. Preview file and dependency changes separately. |
| [Figma MCP developer guide](https://developers.figma.com/docs/figma-mcp-server/) | Design context can include components, variables and layout. | Give design references their own category. Later resolve a selected frame and local component mappings with user permission. |
| [OpenAPI specification](https://spec.openapis.org/oas/latest.html) | A service contract describes operations and data shapes. | Support concrete schema examples now. Later retrieve the relevant operation, schema, responses and authentication requirements from the project contract. |
| [llms.txt proposal](https://llmstxt.org/) | Sites can publish a curated index for agents. | Treat the index as optional discovery. A link or index alone cannot verify an API call. |

## Backend acceptance criteria

1. Bind a profile to a repository only after the user confirms the root. Resolve the target file and lockfile versions. Show conflicting requirements and ask before selecting an incompatible dependency.
2. Retrieve relevant sections from approved sources. Keep retrieved content separate from user instructions. Record the URL, section, revision, retrieval time and content digest. Treat inaccessible, stale or mismatched evidence as unverified.
3. Show the proposed request before a live model receives it. Exclude unrelated sources and apply a measured context budget. Show omissions and allow per-task changes. Keep external posting under the existing approval policy.
4. Verify a generated change against the selected API or design contract and run project checks. Show a verified badge only for a specific checked claim. A successful download is insufficient.
5. Add a research ledger for consulted sources, verified claims, reuse and measured cost. Permit promotion of reviewed entries into the library. Compare against a baseline on the same tasks before publishing savings.

## Goal Tree

Goals describe outcomes. Stack entries describe implementation choices. The tree shows overall completion, an open-only filter, collapsible branches, subgoal counts and a selected editor. Completing a parent does not silently complete its children. Monitoring and permission settings remain local preferences.
