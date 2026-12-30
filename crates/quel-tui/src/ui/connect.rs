use crate::app::App;
use crate::theme;
use crate::ui::centered_rect;
use quel_core::{
    CLOUD_PROVIDER_SPECS, CURATED_MCP_CATALOG, ConnectTab, CreateSkillWizard, GPU_PROVIDER_CATALOG,
    McpConnectModal, QuelBoxSpec, ScheduleWizard, VPS_PROVIDER_CATALOG, check_mcp_bloat_warning,
    filter_gpu_providers, filter_mcp_catalog, filter_vps_providers, generate_oracle_cloud_init,
    parse_natural_schedule,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

/// Phase 6: Unified `/connect` screen (BYO Colab, VPS/Quel Box, Curated MCP Marketplace).
pub fn render_connect_screen(frame: &mut Frame, app: &App, area: Rect, focused: bool) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Tab bar
            Constraint::Min(12),   // Active tab body
            Constraint::Length(6), // Unified Placement Matrix
        ])
        .split(area);

    let c = &app.connect;
    let tab_style = |active: bool| {
        if active {
            Style::default()
                .fg(theme::BG)
                .bg(theme::AMBER)
                .add_modifier(Modifier::BOLD)
        } else {
            theme::muted_style()
        }
    };
    let tabs = Line::from(vec![
        Span::raw(" "),
        Span::styled(
            format!(" [1] VPS Boxes ({}) ", VPS_PROVIDER_CATALOG.len()),
            tab_style(c.tab == ConnectTab::VpsQuelBox),
        ),
        Span::raw(" "),
        Span::styled(
            " [2] MCP & Plugins (OAuth) ",
            tab_style(c.tab == ConnectTab::McpMarketplace),
        ),
        Span::raw(" "),
        Span::styled(
            format!(" [3] GPU & Colab ({}) ", GPU_PROVIDER_CATALOG.len()),
            tab_style(c.tab == ConnectTab::GpuColab),
        ),
        Span::raw(" "),
        Span::styled(
            " [4] Brains & CLIs ",
            tab_style(c.tab == ConnectTab::BrainsClis),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(tabs).block(theme::panel_block("Unified /connect Hub", focused)),
        chunks[0],
    );

    match c.tab {
        ConnectTab::VpsQuelBox => render_vps_tab(frame, app, chunks[1]),
        ConnectTab::McpMarketplace => render_mcp_marketplace_tab(frame, app, chunks[1]),
        ConnectTab::GpuColab => render_gpu_tab(frame, app, chunks[1]),
        ConnectTab::BrainsClis => render_brains_tab(frame, app, chunks[1]),
    }

    // Unified Compute Placement Matrix
    let matrix = vec![
        Line::from(vec![
            Span::styled(
                "  Local (Warden)   ",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Fast everyday coding & chat · local Warden sandbox",
                theme::muted_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  VPS (quel-box)   ", theme::amber_bold()),
            Span::styled(
                "24/7 PC-off schedules, @ceo/@growth, 10+ bots · clean git bundle sync",
                theme::muted_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled(
                "  Colab (GPU Burst)",
                Style::default()
                    .fg(theme::PRIMARY)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Heavy builds, ML, FLUX imagegen, video · Semaphore(1) + 5m auto-stop",
                theme::muted_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Auto Offload     ", theme::emerald_style()),
            Span::styled(
                "Local while RAM free -> spill to VPS (<20% RAM) -> GPU burst to Colab",
                theme::muted_style(),
            ),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(matrix)
            .block(theme::panel_block(
                "Agent Compute Placement Matrix (choose in /create-bot or /schedule)",
                false,
            ))
            .wrap(Wrap { trim: false }),
        chunks[2],
    );
}

fn render_vps_tab(frame: &mut Frame, app: &App, area: Rect) {
    let c = &app.connect;
    let modes = [
        "[a] Auto-Discover + 20 VPS Catalog",
        "[b] Cloud-Init (Oracle/Hetzner)",
        "[c] 1-Line `quel pair`",
    ];
    let mut header_spans = vec![Span::raw("  ")];
    for (idx, m) in modes.iter().enumerate() {
        let st = if idx == c.vps_mode {
            theme::amber_bold()
        } else {
            theme::muted_style()
        };
        header_spans.push(Span::styled(format!(" {m} "), st));
        if idx + 1 < modes.len() {
            header_spans.push(Span::styled("│", theme::muted_style()));
        }
    }

    let mut lines = vec![
        Line::from(header_spans),
        Line::from(Span::styled(
            "  [↑/↓] browse · [f] category · [Enter] open & copy pair · [p] copy `quel pair` · [t] test Warden · [g] Ed25519 key · [r] scan",
            theme::muted_style(),
        )),
        Line::from(""),
    ];

    match c.vps_mode {
        0 => {
            // Connected / auto-discovered boxes (Tailscale + ~/.ssh/config + saved DB boxes)
            let discovered_total =
                c.tailscale_peers.len() + c.ssh_config_hosts.len() + c.remote_boxes.len();
            let cli_summary = if c.detected_cloud_clis.is_empty() {
                "none".into()
            } else {
                c.detected_cloud_clis.join(", ")
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  AUTO-DISCOVERED BOXES ({discovered_total})  "),
                    Style::default()
                        .fg(theme::PRIMARY)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("CLIs: {cli_summary}"), theme::muted_style()),
            ]));
            for p in c.tailscale_peers.iter().take(2) {
                let dot = if p.online { "● " } else { "○ " };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {dot}"),
                        if p.online {
                            theme::emerald_style()
                        } else {
                            theme::muted_style()
                        },
                    ),
                    Span::styled(format!("{:<18} ", p.hostname), theme::amber_bold()),
                    Span::styled(
                        format!("{:<16} ", p.ip),
                        Style::default().fg(theme::PRIMARY),
                    ),
                    Span::styled("Tailscale Linux", theme::muted_style()),
                ]));
            }
            for h in c.ssh_config_hosts.iter().take(2) {
                lines.push(Line::from(vec![
                    Span::styled("  ● ", theme::emerald_style()),
                    Span::styled(format!("{:<18} ", h.alias), theme::amber_bold()),
                    Span::styled(
                        format!("{:<22} ", h.ssh_target()),
                        Style::default().fg(theme::PRIMARY),
                    ),
                    Span::styled("~/.ssh/config", theme::muted_style()),
                ]));
            }
            for b in c.remote_boxes.iter().take(2) {
                let w_badge = if b.warden_ready {
                    "🛡 Warden READY"
                } else {
                    "press [t] to test Warden"
                };
                lines.push(Line::from(vec![
                    Span::styled("  ● ", theme::emerald_style()),
                    Span::styled(format!("{:<18} ", b.name), theme::amber_bold()),
                    Span::styled(
                        format!("{:<22} ", b.ssh_target),
                        Style::default().fg(theme::PRIMARY),
                    ),
                    Span::styled(w_badge, theme::emerald_style()),
                ]));
            }
            if discovered_total == 0 {
                lines.push(Line::from(Span::styled(
                    "  None discovered yet — press [r] to scan Tailscale & ~/.ssh/config, or pick from 20 VPS providers below.",
                    theme::muted_style(),
                )));
            }
            lines.push(Line::from(""));

            let items = filter_vps_providers(c.vps_category_filter);
            let cat_label = match c.vps_category_filter {
                None => format!("All ({})", VPS_PROVIDER_CATALOG.len()),
                Some(cat) => cat.label().to_string(),
            };
            lines.push(Line::from(vec![Span::styled(
                format!("  20 VPS PROVIDERS · Filter [f]: {cat_label}"),
                theme::amber_bold(),
            )]));
            let cur = if items.is_empty() {
                0
            } else {
                c.vps_catalog_cursor % items.len()
            };
            let used = lines.len();
            let max_visible = (area.height as usize).saturating_sub(used + 3).max(3);
            let start = cur.saturating_sub(max_visible.saturating_sub(2));
            for (idx, spec) in items.iter().enumerate().skip(start).take(max_visible) {
                let sel = idx == cur;
                let marker = if sel { "▸ " } else { "  " };
                let st = if sel {
                    theme::amber_bold()
                } else {
                    Style::default().fg(theme::PRIMARY)
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {marker}{:<22} ", spec.name), st),
                    Span::styled(
                        format!("[{:<16}] ", spec.category.label()),
                        theme::emerald_style(),
                    ),
                    Span::styled(spec.specs_and_price, theme::muted_style()),
                ]));
                if sel {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "      Connect: {} · Press [Enter] to open console + copy `quel pair`",
                            spec.connect_path.badge()
                        ),
                        theme::muted_style(),
                    )));
                }
            }
        }
        1 => {
            let preview = generate_oracle_cloud_init(&QuelBoxSpec {
                hostname: c.vps_hostname.clone(),
                ssh_user: "ubuntu".into(),
                tailscale_authkey_placeholder: c.vps_authkey.clone(),
            });
            lines.push(Line::from(Span::styled(
                "  Paste into Oracle Always Free (24GB ARM) / Hetzner / DO User Data (Tailscale SSH + UFW lockdown + Warden + linger):",
                theme::emerald_style(),
            )));
            for l in preview.lines().take(12) {
                lines.push(Line::from(Span::styled(
                    format!("  {l}"),
                    theme::muted_style(),
                )));
            }
        }
        _ => {
            lines.push(Line::from(vec![
                Span::styled("  Target SSH Host: ", theme::muted_style()),
                Span::styled(&c.vps_user_host, theme::amber_bold()),
            ]));
            lines.push(Line::from(Span::styled(
                "  Zero-SSH-Key 1-Line Pair: [1/4 Tailscale SSH] -> [2/4 UFW tailscale0] -> [3/4 Bubblewrap + Warden] -> [4/4 linger]",
                Style::default().fg(theme::PRIMARY),
            )));
            lines.push(Line::from(Span::styled(
                "  Press [p] to copy `quel pair` 1-liner, [g] to generate ~/.config/quel/keys/quel_ed25519, or [e] to export script.",
                theme::emerald_style(),
            )));
        }
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "VPS Boxes Zero-SSH Connect (/connect vps)",
                false,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_gpu_tab(frame: &mut Frame, app: &App, area: Rect) {
    let c = &app.connect;
    let gpus = filter_gpu_providers(c.gpu_tier_filter);
    let tier_label = match c.gpu_tier_filter {
        None => format!("All ({} GPU providers)", GPU_PROVIDER_CATALOG.len()),
        Some(t) => t.label().to_string(),
    };
    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!("  Tier [f]: {tier_label}  "), theme::amber_bold()),
            Span::styled(
                "· [↑/↓] browse · [Enter] 1-click launch / export Colab bridge notebook",
                theme::muted_style(),
            ),
        ]),
        Line::from(""),
    ];
    let cur = if gpus.is_empty() {
        0
    } else {
        c.gpu_cursor % gpus.len()
    };
    let max_visible = (area.height as usize).saturating_sub(5).max(3);
    let start = cur.saturating_sub(max_visible.saturating_sub(2));
    for (idx, spec) in gpus.iter().enumerate().skip(start).take(max_visible) {
        let sel = idx == cur;
        let marker = if sel { "▸ " } else { "  " };
        let st = if sel {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {marker}{:<28} ", spec.name), st),
            Span::styled(
                format!("[{:<12}] ", spec.tier.label()),
                theme::emerald_style(),
            ),
            Span::styled(spec.gpu_summary, theme::muted_style()),
        ]));
        if sel {
            lines.push(Line::from(Span::styled(
                format!("      Flow: {}", spec.connect_flow),
                theme::muted_style(),
            )));
        }
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "10 GPU & Notebook Providers (/connect gpu)",
                false,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_brains_tab(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "  Auto-detected local CLIs & 1-click Cloud OAuth/API keys · Press [Enter] to configure in /providers",
            theme::muted_style(),
        )),
        Line::from(""),
        Line::from(Span::styled("  LOCAL AGENT CLIs", theme::amber_bold())),
    ];
    for rt in app.state.runtimes.iter().take(6) {
        let badge = if rt.detected {
            "● READY  "
        } else {
            "○ missing"
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {badge} "),
                if rt.detected {
                    theme::emerald_style()
                } else {
                    theme::muted_style()
                },
            ),
            Span::styled(
                format!("{:<16} ", rt.name),
                Style::default().fg(theme::PRIMARY),
            ),
            Span::styled(&rt.tier, theme::muted_style()),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "  CLOUD PROVIDERS (1-CLICK PKCE & KEYCHAIN)",
        theme::amber_bold(),
    )));
    for spec in CLOUD_PROVIDER_SPECS.iter().take(6) {
        let ok = app.connected_cloud_providers.contains(&spec.id);
        lines.push(Line::from(vec![
            Span::styled(
                if ok {
                    "  ● KEYCHAIN "
                } else {
                    "  ○ not set  "
                },
                if ok {
                    theme::emerald_style()
                } else {
                    theme::muted_style()
                },
            ),
            Span::styled(spec.label, Style::default().fg(theme::PRIMARY)),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "Brains, Local CLIs & Cloud Providers (/connect brains)",
                false,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_mcp_marketplace_tab(frame: &mut Frame, app: &App, area: Rect) {
    let c = &app.connect;
    let items = filter_mcp_catalog(&c.mcp_search, c.mcp_category_filter);
    let cat_label = match c.mcp_category_filter {
        None => format!("All ({} connectors)", CURATED_MCP_CATALOG.len()),
        Some(cat) => cat.label().to_string(),
    };
    let search_label = if c.mcp_search_active {
        format!("Search: {}█", c.mcp_search)
    } else if !c.mcp_search.is_empty() {
        format!("Search: {} [s]", c.mcp_search)
    } else {
        "[s] Search (gmail, drive, buffer...)".into()
    };

    let mut lines = vec![Line::from(vec![
        Span::styled(
            format!("  Category [f]: {cat_label}  "),
            theme::amber_bold(),
        ),
        Span::styled(
            format!("· Connected: {}  · ", c.connected_mcps.len()),
            theme::emerald_style(),
        ),
        Span::styled(
            search_label,
            if c.mcp_search_active {
                theme::amber_bold()
            } else {
                theme::muted_style()
            },
        ),
    ])];
    if let Some(warn) = check_mcp_bloat_warning(c.connected_mcps.len()) {
        lines.push(Line::from(Span::styled(
            format!("  ⚠ {warn}"),
            theme::coral_style(),
        )));
    }
    lines.push(Line::from(""));

    let cur = if items.is_empty() {
        0
    } else {
        c.mcp_cursor % items.len()
    };
    // Window visible items around cursor so Up/Down always stays on screen!
    let header_rows = lines.len();
    let max_visible = (area.height as usize)
        .saturating_sub(header_rows + 4)
        .max(3);
    let start = cur.saturating_sub(max_visible.saturating_sub(2));
    for (idx, entry) in items.iter().enumerate().skip(start).take(max_visible) {
        let sel = idx == cur;
        let is_on = c.connected_mcps.iter().any(|id| id == entry.id);
        let marker = if sel { "▸ " } else { "  " };
        let badge = if is_on { "[x] " } else { "[ ] " };
        let st = if sel {
            theme::amber_bold()
        } else if is_on {
            theme::emerald_style()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        let ram_badge = entry.ram_badge(None);
        let auth_tag = entry.auth_kind().label();
        lines.push(Line::from(vec![
            Span::styled(format!("  {marker}{badge}"), st),
            Span::styled(format!("{:<24} ", entry.name), st),
            Span::styled(
                format!("{:<16} ", ram_badge),
                if ram_badge.contains("0 MiB") {
                    theme::emerald_style()
                } else {
                    theme::muted_style()
                },
            ),
            Span::styled(
                format!("~{:>4} tok · {auth_tag}", entry.est_tokens),
                theme::muted_style(),
            ),
        ]));
        if sel {
            lines.push(Line::from(Span::styled(
                format!(
                    "        {} · [o] 1-click browser auth · [Enter] configure",
                    entry.description
                ),
                theme::muted_style(),
            )));
        }
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(theme::panel_block(
                "Curated MCP Marketplace (registry.modelcontextprotocol.io -> quel-mcp-mux)",
                false,
            ))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Phase 6: 4-step `/create-skill` modal.
pub fn render_create_skill_modal(frame: &mut Frame, w: &CreateSkillWizard, area: Rect) {
    let modal = centered_rect(76, 76, area);
    frame.render_widget(Clear, modal);

    let outer = theme::modal_block("Create Skill (/create-skill)");
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(inner);

    let steps = [
        "1. Name & Goal",
        "2. Triggers & Tools",
        "3. Steps & Check",
        "4. Preview & Save",
    ];
    let mut spans = vec![Span::raw(" ")];
    for (idx, label) in steps.iter().enumerate() {
        let st = if idx == w.step {
            Style::default()
                .fg(theme::BG)
                .bg(theme::AMBER)
                .add_modifier(Modifier::BOLD)
        } else if idx < w.step {
            theme::emerald_style()
        } else {
            theme::muted_style()
        };
        spans.push(Span::styled(format!(" {label} "), st));
        if idx + 1 < steps.len() {
            spans.push(Span::styled(" › ", theme::muted_style()));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), chunks[0]);

    if let Some(path) = &w.created_path {
        let done = vec![
            Line::from(""),
            Line::from(Span::styled(
                "  ✓ SKILL.md Created & SHA-256 Lockfile Updated!",
                theme::emerald_style().add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("  Path:   ", theme::muted_style()),
                Span::styled(path, theme::amber_bold()),
            ]),
            Line::from(vec![
                Span::styled("  SHA256: ", theme::muted_style()),
                Span::styled(
                    w.created_sha256.as_deref().unwrap_or(""),
                    Style::default().fg(theme::PRIMARY),
                ),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "  Registered in /skills immediately. Press [Esc] or [Enter] to close.",
                theme::muted_style(),
            )),
        ];
        frame.render_widget(Paragraph::new(done).wrap(Wrap { trim: false }), chunks[1]);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                " [Enter/Esc] Done",
                theme::muted_style(),
            ))),
            chunks[2],
        );
        return;
    }

    let field_line = |label: &str, val: &str, active: bool| -> Line<'static> {
        let st = if active {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        Line::from(vec![
            Span::styled(format!("  {label:<16} "), theme::muted_style()),
            Span::styled(
                if active {
                    format!("{val}█")
                } else {
                    val.to_string()
                },
                st,
            ),
        ])
    };

    let body = match w.step {
        0 => vec![
            Line::from(""),
            field_line("Skill Name:", &w.name, w.field_focus == 0),
            Line::from(""),
            field_line("Description:", &w.description, w.field_focus == 1),
            Line::from(""),
            Line::from(vec![
                Span::styled(
                    "  Scope [Space]:   ",
                    if w.field_focus == 2 {
                        theme::amber_bold()
                    } else {
                        theme::muted_style()
                    },
                ),
                Span::styled(
                    if w.save_global {
                        "Global (~/.local/share/quel/skills)"
                    } else {
                        "Project (.quel/skills)"
                    },
                    if w.field_focus == 2 {
                        theme::amber_bold()
                    } else {
                        theme::emerald_style()
                    },
                ),
            ]),
        ],
        1 => vec![
            Line::from(""),
            field_line("Triggers:", &w.triggers, w.field_focus == 0),
            Line::from(""),
            field_line("Tools / MCPs:", &w.tools, w.field_focus == 1),
        ],
        2 => vec![
            Line::from(""),
            field_line("Steps (; sep):", &w.steps_text, w.field_focus == 0),
            Line::from(""),
            field_line("Verify Check:", &w.verification_check, w.field_focus == 1),
        ],
        _ => {
            let preview = quel_core::render_skill_markdown(&w.to_draft());
            preview
                .lines()
                .take(15)
                .map(|l| {
                    Line::from(Span::styled(
                        format!("  {l}"),
                        Style::default().fg(theme::PRIMARY),
                    ))
                })
                .collect()
        }
    };
    frame.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }), chunks[1]);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " [Tab] Switch field · [Enter] Next / Save SKILL.md · [Shift+Tab] Back · [Esc] Cancel",
            theme::muted_style(),
        ))),
        chunks[2],
    );
}

/// Phase 6: Natural-language `/schedule` modal.
pub fn render_schedule_modal(frame: &mut Frame, w: &ScheduleWizard, area: Rect) {
    let modal = centered_rect(74, 62, area);
    frame.render_widget(Clear, modal);

    let outer = theme::modal_block("Schedule Bot (/schedule)");
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let parsed = parse_natural_schedule(&w.when_text);
    let fl = |label: &str, val: &str, active: bool| -> Line<'static> {
        let st = if active {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        Line::from(vec![
            Span::styled(format!("  {label:<16} "), theme::muted_style()),
            Span::styled(
                if active {
                    format!("{val}█")
                } else {
                    val.to_string()
                },
                st,
            ),
        ])
    };

    let mut lines = vec![
        Line::from(""),
        fl("Bot Handle:", &w.bot_handle, w.field_focus == 0),
        Line::from(""),
        fl("When (NL):", &w.when_text, w.field_focus == 1),
        Line::from(vec![
            Span::styled("  Parsed Timer:    ", theme::muted_style()),
            Span::styled(
                format!("OnCalendar={parsed}"),
                theme::emerald_style().add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(""),
        fl("Prompt / Task:", &w.prompt, w.field_focus == 2),
        Line::from(""),
        Line::from(vec![
            Span::styled("  Compute:         ", theme::muted_style()),
            Span::styled(
                w.target.label(),
                if w.field_focus == 3 {
                    theme::amber_bold()
                } else {
                    theme::emerald_style()
                },
            ),
            Span::styled(
                if w.field_focus == 3 {
                    "  [Space/←/→ cycle]"
                } else {
                    ""
                },
                theme::muted_style(),
            ),
        ]),
        Line::from(""),
    ];

    if let Some(done) = &w.saved_summary {
        lines.push(Line::from(Span::styled(
            format!("  ✓ {done}"),
            theme::emerald_style().add_modifier(Modifier::BOLD),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "  [Tab/↑↓] Field · [Space/←/→] Cycle Compute (on field 4) · [Enter] Save Timer · [Esc] Close",
            theme::muted_style(),
        )));
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Real interactive floating modal to connect/configure/disconnect an MCP connector (Keychain + quel.db).
pub fn render_mcp_connect_modal(frame: &mut Frame, m: &McpConnectModal, area: Rect) {
    let modal = centered_rect(74, 58, area);
    frame.render_widget(Clear, modal);

    let outer = theme::modal_block(format!("Connect MCP · {}", m.name));
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let masked_secret = if m.secret_input.is_empty() {
        if m.already_connected {
            "(saved in OS Keychain — type to replace)".into()
        } else if m.requires_secret {
            format!("(paste {} here)", m.secret_env_hint)
        } else {
            "(no API key required — ready to connect!)".into()
        }
    } else {
        "•".repeat(m.secret_input.len().min(36))
    };

    let fl = |label: &str, val: &str, active: bool| -> Line<'static> {
        let st = if active {
            theme::amber_bold()
        } else {
            Style::default().fg(theme::PRIMARY)
        };
        Line::from(vec![
            Span::styled(format!("  {label:<18} "), theme::muted_style()),
            Span::styled(
                if active {
                    format!("{val}█")
                } else {
                    val.to_string()
                },
                st,
            ),
        ])
    };

    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("  Connector:         ", theme::muted_style()),
            Span::styled(&m.name, theme::amber_bold()),
            Span::styled(
                format!("  {} · {}", m.ram_badge, m.auth_kind_label),
                theme::emerald_style(),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Status:            ", theme::muted_style()),
            if m.already_connected {
                Span::styled(
                    "● CONNECTED (persisted in quel.db)",
                    theme::emerald_style().add_modifier(Modifier::BOLD),
                )
            } else {
                Span::styled("○ Not connected yet", theme::muted_style())
            },
        ]),
        Line::from(""),
        fl("Command / URL:", &m.command_or_url, m.field_focus == 0),
        Line::from(""),
        fl(
            if m.secret_env_hint.is_empty() {
                "Auth Token:"
            } else {
                &m.secret_env_hint
            },
            &masked_secret,
            m.field_focus == 1,
        ),
        Line::from(""),
        Line::from(Span::styled(
            "  Security: Token is stored in OS Keychain (never in quel.db) & gated by Warden.",
            theme::muted_style(),
        )),
        Line::from(""),
    ];

    let mut footer = vec![
        Span::styled(
            if m.supports_oauth && m.secret_input.is_empty() && !m.already_connected {
                "  [Enter/Ctrl+O] 1-Click Browser OAuth  "
            } else {
                "  [Enter] Save & Connect  "
            },
            theme::emerald_style().add_modifier(Modifier::BOLD),
        ),
        Span::styled("· [Ctrl+O] Open Browser  ", theme::amber_bold()),
        Span::styled("· [Tab] Field  ", theme::muted_style()),
    ];
    if m.already_connected {
        footer.push(Span::styled(
            "· [Ctrl+D] Disconnect  ",
            theme::coral_style(),
        ));
    }
    footer.push(Span::styled("· [Esc] Cancel", theme::muted_style()));
    lines.push(Line::from(footer));

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
