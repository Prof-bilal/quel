# Quel avatar research and design

Give Quel a golden felt Q with two tilted dark eyes. Carry the same rounded shapes into four ghosts with distinct colors and props. Keep the expressions simple enough to carry from the hero to the dashboard and the wordmark. Confidence is **medium** in the direction for Quel, pending recognition testing with its users.

## Decision

The research covers public work published or maintained from 2007 through 2026. It asks what makes a mascot family recognizable, how to distinguish roles at dashboard scale, how much personality suits a local-agent product, and how to offer motion on browsers with and without WebGL.

Quel is a local supervisor for coding, browser, and CLI agents on modest hardware. Its audience includes Linux power users, independent builders, and teams that care about resource budgets. They need to see which agent is doing what and whether the runtime is active. The landing page’s primary action is early access. The prototype represents roles and visual states only. It provides no product telemetry or evidence of runtime performance.

## What informed the design

| Claim | Source | Exact excerpt | Date | Confidence |
| --- | --- | --- | --- | --- |
| Shape carries recognition early in a character system. Existing systems use consistent visual treatment across a family. | [Duolingo's shape language](https://blog.duolingo.com/shape-language-duolingos-art-style/), [Material Design product icons](https://m1.material.io/style/icons.html) | “give them space in the composition to be clearly silhouetted” · “unified through concept and execution” | Undated on the opened pages | High for the cross-source design principle |
| Put role labels beside avatars, especially when the symbol is new. | [Nielsen Norman Group](https://www.nngroup.com/articles/icon-usability/) | “a text label must be present alongside an icon to clarify its meaning” | July 27, 2014 | Medium for applying icon guidance to avatars |
| Design and inspect the small variant independently of the hero rendering. | [Google Material Symbols](https://developers.google.com/fonts/docs/material_symbols) | “the stroke weight (thickness) changes as the icon size scales” | Undated in the reviewed section | Medium |
| Give the character personality while keeping the product task in view. | [Firefox’s Kit design notes](https://www.firefox.com/en-US/blog/meet-kit/) | “Kit shows up as a small signal that Firefox is working for you” | March 17, 2026 | Medium as a published design precedent |
| A mascot can inform the identity across surfaces. | [GitHub’s logo guidelines](https://brand.github.com/foundations/logo) | “it represents our mascot, the Octocat” | Undated on the opened page | Medium |
| Ongoing automatic movement needs a way to stop, and a static version can be the default for reduced motion. | [W3C Pause, Stop, Hide](https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html), [W3C reduced-motion technique](https://www.w3.org/WAI/WCAG22/Techniques/css/C39) | “a mechanism for the user to pause, stop, or hide it” · “define static styles” | Living guidance, C39 updated January 12, 2026 | Medium, both references are from W3C |

Other reviewed material included [Google’s Android brand refresh](https://blog.google/products-and-platforms/platforms/android/modern-look/), [Duolingo’s original Duo redesign](https://blog.duolingo.com/reshaping-duo/), [the Duolingo Handbook](https://handbook.duolingo.com/), [GitHub’s illustration process](https://blog.github.com/engineering/user-experience/how-we-illustrate-at-github/), [Valve’s illustration and rendering paper](https://cdn.akamai.steamstatic.com/apps/valve/2007/NPAR07_IllustrativeRenderingInTeamFortress2.pdf), [EvIcon](https://arxiv.org/abs/2305.17609), [MDN’s WebGL best practices](https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/WebGL_best_practices), [MDN’s reduced-motion guide](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/At-rules/@media/prefers-reduced-motion), [Slack’s visual guidelines](https://a.slack-edge.com/a29fb/marketing/img/media-kit/Slack-Brand-Guidelines.pdf), [research on icon-set rating bias](https://pmc.ncbi.nlm.nih.gov/articles/PMC10615954/), and [Luger and Sellen’s study of mismatched conversational-agent expectations](https://www.microsoft.com/en-us/research/wp-content/uploads/2020/04/Like-Having-a-Really-bad-PA.pdf). PubMed’s performance-study abstract and the PMC familiarity paper returned browser checks, so neither supports a finding here.

## Counter-evidence and limits

- **Silhouette and labels.** A strong outline supports recognition, but presentation context changes judgments of pictorial icons. The four designs need to be tested together at 24 px, with the labels present for real use. [Icon-set context study](https://pmc.ncbi.nlm.nih.gov/articles/PMC10615954/)
- **Personality.** Published mascot systems are examples, so they establish feasibility. Studies of conversational agents also document gaps between expected and observed capability. The inference for Quel is to use a face and a status light while keeping mascot gestures decorative and task descriptions explicit. [Luger and Sellen](https://www.microsoft.com/en-us/research/wp-content/uploads/2020/04/Like-Having-a-Really-bad-PA.pdf)
- **Motion.** Three-dimensional turns reveal the shapes; the motion adds a browser capability and resource dependency. The CSS version preserves the distinguishing details in browsers without WebGL, and the prototype offers a motion control. [MDN WebGL best practices](https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/WebGL_best_practices), [W3C Pause, Stop, Hide](https://www.w3.org/WAI/WCAG22/Understanding/pause-stop-hide.html)

## Competitor review and design decisions

I used the [project competitor list](competitors_full_landscape.md) as the scope, covering local runtimes, coding agents, desktop control, overlays, browser automation and creator tools. The primary evidence for visual observations was a desktop Chromium capture of each available hero. The comparisons describe those views. Product positioning and screen content can change by platform or viewport.

| Pattern | Examples observed | Decision for Quel |
| --- | --- | --- |
| The same face works in a navigation bar and in a headline. | [OpenBot.run](https://openbot.run/) places a lilac face with two black marks at both scales. Its [brand kit](https://openbot.run/brand) includes monochrome versions. [Goose](https://goose-docs.ai/) uses a bird silhouette alongside its name. | Use a standalone golden Q with a folded tail and two tilted eyes. Give every team member the same dark oval eyes. |
| A character explains the product's personality. | [IronClaw](https://www.ironclaw.com/) dresses its character in armor. [OpenClaw](https://openclaw.ai/) keeps a compact red emblem above its type. [OpenFang](https://openfang.sh/) draws a character in terminal-style marks. [PicoClaw](https://picoclaw.io/) puts a small character in an illustrated setting. | Give each agent one clear job, a tactile body and a prop. Use a short caption to tell the visitor what selecting that agent means. |
| Large objects can occupy their own side of the page. | [Cua](https://cua.ai/) uses floating keycaps, [Open.bot](https://open.bot/) uses a gradient orb, and [Agent of Empires](https://agent-of-empires.com/) leads with an interface preview. | Give the selected character its own space above the runtime preview. The later OpenBot and Turnstone references led to a centered black hero with four teammates peeking over the Quel wordmark. |
| The product can carry the hero. | [Conductor](https://conductor.build/), [Nimbalyst](https://nimbalyst.com/), [GitHub Copilot](https://github.com/features/copilot), [OpenCode](https://opencode.ai/) and [Warp](https://www.warp.dev/) feature the work surface or examples. [Vibe Kanban](https://vibekanban.com/) and [Paradev](https://superset.sh/) foreground the promise in large type. | Keep the first action tied to the runtime preview. Let visitors inspect a role without leaving the page. |

The broader visual sample included [ZeroClaw](https://zeroclawlabs.ai/), [NullClaw](https://nullclaw.io/), [NanoClaw](https://nanoclaw.dev/), [Cursor](https://cursor.com/), [Bytebot](https://bytebot.ai/), [Screenpipe](https://screenpi.pe/), [Pieces](https://pieces.app/), [Cluely](https://cluely.com/), [Browser Use](https://browser-use.com/), [Stagehand](https://stagehand.dev/), [Skyvern](https://skyvern.com/), [n8n](https://n8n.io/), [Lindy](https://lindy.ai/), [Buffer](https://buffer.com/), [Postiz](https://postiz.com/), [Screen Studio](https://screen.studio/) and [OpusClip](https://opus.pro/). These pages helped compare type, app examples and page composition. Some sites returned partial renders or timed out. I excluded those from visual conclusions, including Raycast, Gumloop, Simular, Descript and CrewAI. Glass and Limitless lacked a verifiable current hero in this review.

## Mascot and motion specification

The supplied Omarchy Bot screenshot established the ghost bodies and orange props. The felt reference informed the texture. The header and app icon use a compact two-eye emblem that can stand alone at small sizes. The four models have an asymmetric five-fold hem, rosy cheeks and matching eyes. The engineering source of truth for their colors is [GhostAvatars.jsx](../web/components/GhostAvatars.jsx).

| Character | Visual cue | Intended reading |
| --- | --- | --- |
| Core | Golden wool, dark headphones and a microphone | Coordinates agents |
| Scout | Seafoam wool and binoculars | Looks for evidence |
| Builder | Lilac wool, hard hat and wrench | Builds and checks code |
| Studio | Coral wool and clipboard | Prepares material for publishing |

Core starts above the runtime preview. Choosing one of the four teammates on the wordmark updates the caption and brings the selected mascot up from behind the preview. Idle turns and blinks use staggered timing. The pause button stops ambient motion. Reduced motion gives a still composition and immediate selection. The CSS alternative uses filtered grain, colored silhouettes and animated arms when WebGL is unavailable. The gallery includes large views and 24 px samples.

## Still to validate

- **Role recognition.** Show the four unlabeled silhouettes at 24 px and at hero size to target users. Record which roles and pairs they confuse. Then test the labeled set in the dashboard context.
- **Brand fit.** Compare the felt ghosts with the earlier hardware character direction using the same copy and layout. Ask what the product does before asking which style they prefer.
- **Device cost.** Measure frame time and main-thread activity over a sustained session on a low-end Linux laptop and a mobile device. Headless verification alone does not establish those costs.
