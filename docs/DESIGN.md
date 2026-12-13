# Quel Design System (`DESIGN.md`)

> **Aesthetic Direction:** Neutral Graphite Grey native desktop workstation (Linear / Zed / Raycast craft). Zero purple-gradient AI slop, zero Electron chrome, crisp 1px structural borders, tabular monospace metrics, and WCAG 2.2 AA/AAA verified contrast across every surface.
> **Target Stack:** Rust `egui 0.32.3` (`quel/ui`) supporting **Alive Mode** (animated GPU avatar + smooth springs) and **Low / Static Mode** (static pre-baked avatar, `0 ms` motion, `wl_shm` CPU rasterization, `15–22 MiB` PSS, `0.00%` idle CPU/GPU).

---

## 1. Color System — Graphite Grey Palette

### 1.1 Graphite Grey Dark *(Default Primary Theme)*
5 neutral graphite elevation steps from recessed canvas (`#111214`) to elevated popovers (`#2A2E35`):

| Token | Hex | `egui::Color32` | Usage | Verified WCAG 2.2 Contrast |
| :--- | :--- | :--- | :--- | :--- |
| `bg.canvas` | `#111214` | `(17, 18, 20)` | Window backdrop, recessed wells, diff gutters | Level 0 |
| `bg.rail` | `#16181B` | `(22, 24, 27)` | Left navigation rail, top status bar | Level 1 |
| `bg.panel` | `#1B1D21` | `(27, 29, 33)` | Primary workspace panels, chat stream, inspectors | Level 2 |
| `bg.card` | `#22252A` | `(34, 37, 42)` | Cards, text inputs, Kanban tiles, code blocks | Level 3 |
| `bg.elevated` | `#2A2E35` | `(42, 46, 53)` | Command palette (`Ctrl+K`), popovers, dropdowns, modals | Level 4 |
| `bg.hover` | `#262A30` | `(38, 42, 48)` | Subtle list/row hover fill | — |
| `bg.selected` | `#30353D` | `(48, 53, 61)` | Active tab, selected row/card | — |
| `border.subtle` | `#24272D` | `(36, 39, 45)` | Hairline 1px section dividers | Structural |
| `border.default` | `#343942` | `(52, 57, 66)` | 1px card, input, button, and table borders | Structural |
| `border.strong` | `#484F5C` | `(72, 79, 92)` | Hovered input border, active pane splitters | Structural |
| `border.focus` | `#6B96F5` | `(107, 150, 245)` | 1.5px keyboard focus ring, active pane highlight | **5.87:1** on `panel` (AA UI) |
| `fg.primary` | `#ECEEF2` | `(236, 238, 242)` | Primary copy, headings, code, active icons | **14.53:1** on `panel`, **13.23:1** on `card` (AAA) |
| `fg.secondary` | `#A6ADBA` | `(166, 173, 186)` | Secondary labels, timestamps, inactive tabs | **7.48:1** on `panel` (AAA), **6.81:1** on `card` (AA) |
| `fg.muted` | `#8D95A5` | `(141, 149, 165)` | Placeholders, metadata hints, disabled labels | **5.61:1** on `panel`, **4.53:1** on `elevated` (AA) |
| `accent.primary` | `#5B8DEF` | `(91, 141, 239)` | Primary CTA fill, active toggle, progress bar | `#0E1116` on `#5B8DEF` = **5.85:1** (AA) |
| `accent.text` | `#7CA5F8` | `(124, 165, 248)` | Links, active nav icon/label, `@agent` mentions | **6.91:1** on `panel` (AA) |
| `status.pass` | `#47C180` | `(71, 193, 128)` | Pass / `OBSERVED` / diff `+` / healthy daemon | **7.40:1** on `panel` (AAA) |
| `status.warn` | `#E0A43E` | `(224, 164, 62)` | Warning / `INFERRED` / HITL approval pending / 80% budget | **7.67:1** on `panel` (AAA) |
| `status.danger` | `#EC7070` | `(236, 112, 112)` | Critical / blocked exfil / diff `-` / destructive CTA | **5.72:1** on `panel` (AA) |
| `status.info` | `#5EB0E0` | `(94, 176, 224)` | Active tool call / running state / info badge | **7.04:1** on `panel` (AAA) |

### 1.2 Stone Grey Light *(Optional Daylight Theme)*
| Token | Hex | `egui::Color32` | Verified WCAG 2.2 Contrast |
| :--- | :--- | :--- | :--- |
| `bg.canvas` / `rail` / `panel` / `card` | `#EAECEF` / `#EFF1F4` / `#F5F6F8` / `#FFFFFF` | — | 4 clean light-grey steps |
| `border.subtle` / `default` / `focus` | `#DFE3E8` / `#C8CFD8` / `#2B5FC7` | — | `focus` **5.45:1** on `panel` |
| `fg.primary` / `secondary` / `muted` | `#16181D` / `#4A515E` / `#5E6675` | — | **16.42:1** / **7.38:1** / **5.34:1** on `panel` |
| `accent.primary` / `accent.text` | `#2B5FC7` / `#2454B5` | — | `#FFFFFF` on `#2B5FC7` = **5.89:1** |
| `status.pass` / `warn` / `danger` / `info` | `#1A7A46` / `#945D06` / `#BE3434` / `#1B6B9A` | — | All **>= 4.96:1** on `panel` (AA) |

> **Theme Hot-Reload:** Users can override any token in `~/.config/quel/theme.toml` (auto-reloaded via `notify` in `<1 ms`).

---

## 2. Typography Scale

- **UI Font:** `Inter` (`Regular 400`, `Medium 500`, `SemiBold 600` — OFL-1.1).
- **Code & Metrics Font:** `JetBrains Mono` (`Regular 400`, `Medium 500` — OFL-1.1) — mandatory for all token counts, `$` costs, RAM MB, latencies, diffs, file paths, and `ev_*` IDs so streaming numbers never jitter horizontally.
- **Note:** Disable `eframe`'s `default_fonts` feature in `Cargo.toml` to avoid bundling redundant Hack/Ubuntu fonts.

| Token | Family | Size | Line Height | Weight | Usage |
| :--- | :--- | ---: | ---: | ---: | :--- |
| `type.micro` | Inter / Mono | `11.0 px` | `15.0 px` | 500 | Status bar pills, kbd shortcut caps, timestamps, epistemic tags |
| `type.caption` | Inter | `12.0 px` | `16.0 px` | 400/500 | Table headers, secondary metadata, rail section labels |
| `type.body` | Inter | `13.5 px` | `20.0 px` | 400 | Primary UI copy, chat messages, list items, ticket descriptions |
| `type.code` | JetBrains Mono | `12.5 px` | `19.0 px` | 400 | Code blocks, unified diffs, terminal output, tabular KPIs |
| `type.subhead` | Inter | `15.0 px` | `21.0 px` | 600 | Panel headers, card titles, modal headers |
| `type.title` | Inter | `18.0 px` | `24.0 px` | 600 | View titles, Morning Brief header, empty-state headlines |

---

## 3. Spatial Grid, Radii & Chrome Metrics

- **4px Base Grid:** `space.1 = 4`, `space.2 = 8`, `space.3 = 12`, `space.4 = 16`, `space.6 = 24`, `space.8 = 32` px.
- **Border Radii:** `radius.xs = 3` (kbd caps/badges), `radius.sm = 5` (buttons/inputs/tabs), `radius.md = 7` (cards/code blocks), `radius.lg = 10` (modals/command palette), `radius.pill = 999` (status dots).
- **Borders:** Pixel-aligned `1.0 px` hairline (`border.default`) on cards/inputs; `1.5 px` (`border.focus`) on keyboard focus.
- **Chrome Dimensions:** Left icon rail `48 px` (expands to `200 px` when pinned), top bar `38 px`, compact list row `28 px`, tab bar `30 px`.

---

## 4. Dual-Mode Visual & Performance Contract (`Alive Mode` vs. `Low / Static Mode`)

Both modes share **100% identical colors, typography, and layout geometry** (zero layout shift on toggle). Switching modes triggers an in-place `execve("/proc/self/exe", ["--mode=low|alive", ...])` (~35–65 ms) so Low Mode genuinely unmaps `libLLVM.so` + `libgallium` (`36 MiB`).

| Property | **Alive Mode** (`wayland_gl.rs` / GPU) | **Low / Static Mode** (`wayland_shm.rs` / CPU) |
| :--- | :--- | :--- |
| **Avatar** | Animated 3D GLSL shader (`ghost.frag`), 3-tier adaptive FPS (`60` active → `25` ambient → `0 FPS` `IdleSleep` after 15s) | Static pre-baked RGBA avatar (`mascot_cpu.rs`, `~36 KiB` cached), zero animation |
| **Motion** | `90 ms` fast / `160 ms` panel spring (`animation_time = 0.12`) | `0 ms` instant state swap (`animation_time = 0.0`) |
| **Elevation** | Soft card shadow (`#00000040`, blur 8) & modal shadow (`#00000070`, blur 24) | `Shadow::NONE` — flat crisp `1 px` `border.default` / `border.strong` |
| **Idle CPU / GPU / PSS** | `0.00%` after 15s Auto-Sleep · `55–60 MiB` PSS | **`0.00%` immediate** · **`0%` GPU always** · **`15–22 MiB` PSS** |

---

## 5. Verified Rust UI Crate Stack (`egui 0.32.3` Compatible — 100% MIT / Apache-2.0)

| Purpose | Crate & Exact Version (`egui 0.32.3`) | License | Why Chosen / Bloat Guardrail |
| :--- | :--- | :--- | :--- |
| **Core Native UI** | `egui = "0.32.3"`, `eframe = { version = "0.32.3", default-features = false, features = ["glow", "wayland", "x11"] }` | `MIT OR Apache-2.0` | Already running at `119 ms` cold start; drop `default_fonts` to trim binary |
| **Pane Tiling & Layouts** | `egui_tiles = "0.13"` | `MIT OR Apache-2.0` | Battle-tested by Rerun; horizontal/vertical/grid/tab splits + clean `serde` layout blueprints |
| **Virtualized Tables** | `egui_table = "0.4"` | `MIT OR Apache-2.0` | O(visible rows) RAM for 100k+ finance ledgers, REA symbol tables, and audit logs |
| **Charts & Sparklines** | `egui_plot = "0.33"` *(targets `egui 0.32`!)* | `MIT OR Apache-2.0` | Token burn, cache hit %, RAM usage, and retention sparklines |
| **Markdown & Diffs** | `egui_commonmark = { version = "0.21", default-features = false }` | `MIT OR Apache-2.0` | **NO `syntect`** (saves `+8–15 MB` RSS); pair with a ~150-LOC lightweight keyword/diff highlighter |
| **Crisp Icons** | `egui-phosphor = { version = "0.10", default-features = false, features = ["regular"] }` | `MIT OR Apache-2.0` | Linear/Raycast 1.5px stroke icons in a single ~380 KB font atlas (zero SVG runtime bloat) |
| **Kanban Drag-and-Drop** | `egui_dnd = "0.13"` | `MIT` | Smooth reorderable Org Board Kanban cards & priority queues |
| **Low Mode CPU Raster** | Custom ~250-LOC `epaint::ClippedPrimitive` scanline rasterizer → `sctk` `wl_shm` | Internal | Zero extra deps, works directly on `egui 0.32.3`, skips Mesa/LLVM completely |
| **OS Helpers** | `rfd = { version = "0.15", default-features = false, features = ["xdg-portal"] }`, `arboard = "3"`, `notify = "8"` | `MIT` / `Apache-2.0` / `CC0-1.0` | Native file dialogs (no GTK3 on Wayland), clipboard, `<1 ms` `theme.toml` hot-reload |

---

## 6. Core Reusable Component Catalog (`ui/src/design/`)

Every view in Quel is assembled from these standardized, theme-tokenized primitives (also powering `Quel-A2UI` agent-generated panes):
- **`PanelCard`:** `bg.card` fill, `1 px border.default`, `radius.md`, optional header bar + action slot.
- **`MetricPill` & `KpiCard`:** Monospace value + colored delta badge (`status.pass`/`danger`) + optional mini `egui_plot` sparkline.
- **`ApprovalCard`:** Uniform HITL gate showing Risk Tier (`L1`/`L2`), Action Summary, Target/Diff preview, Exact `$` Cost, and `[Approve]` / `[Edit]` / `[Reject & Teach Taste]`.
- **`ScorecardView`:** Shared by UI Rater, Backend Rater, and Lab A/B Arena — Stage 1 deterministic `$0` status bar + Stage 2 multi-lens progress bars + `[Override & Teach Taste]`.
- **`EpistemicChip`:** Color-coded `[OBSERVED]` (`status.pass`), `[INFERRED]` (`status.warn`), `[UNKNOWN]` (`fg.muted`), and clickable `[ev_123]` citation chips.
- **`CommandPalette` (`Ctrl+K`):** Floating `bg.elevated` modal (`radius.lg`) for instant tab switching, `/pin <url>`, `/mode low|alive`, `/ticket`, and agent summoning.
