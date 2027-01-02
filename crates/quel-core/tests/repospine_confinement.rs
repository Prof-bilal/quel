//! QSEC-012 (Issue #28) security, confinement, budget, and regression test suite.
//! Uses exclusively synthetic disposable fixtures in temporary directories.

#[cfg(unix)]
mod unix_tests {
    use quel_core::abilities::preflight::run_ability_preflight;
    use quel_core::context::{RepoSpineLimits, RepoSpineReader};
    use quel_core::mcp_mux::native::{NativeMcpState, execute_native_sync};
    use quel_core::models::{Bot, BotPowers, BotRole, PoolState};
    use quel_core::orchestrator::mission::MissionMode;
    use quel_core::orchestrator::{scan_project_readonly, scan_project_readonly_light};
    use quel_core::runtime::tier1_tools::{
        PreExecApproval, Tier1ToolCall, Tier1ToolPolicy, execute_tier1_tool,
    };
    use serde_json::json;
    use std::ffi::CString;
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};

    fn make_fifo(path: &Path) {
        let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
        assert_eq!(rc, 0, "mkfifo failed for {}", path.display());
    }

    fn make_bot(wt: &Path, powers: BotPowers) -> Bot {
        Bot {
            name: "AuditBot".into(),
            handle: "@audit".into(),
            role: BotRole::CodingBuilder,
            pool: PoolState::Cold,
            runtime: "anthropic/native".into(),
            provider: "anthropic".into(),
            model: "claude-sonnet-4-6".into(),
            effort: "medium".into(),
            worktree: wt.to_string_lossy().into_owned(),
            rss_mib: 2.0,
            status_text: "Ready".into(),
            instructions: String::new(),
            powers,
            avatar: "🤖".into(),
        }
    }

    #[test]
    fn valid_workspace_and_valid_index_returns_repospine_symbols() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("repo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();
        fs::write(root.join("README.md"), "# Demo Project\nSafe summary.\n").unwrap();
        fs::write(
            root.join("src/engine.rs"),
            "pub struct EngineCore {}\npub fn start_engine() {}\n",
        )
        .unwrap();

        let db = root.join(".codeatlas/context.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
             INSERT INTO symbols VALUES('src/engine.rs', 'struct', 'EngineCore', 1, 1);
             INSERT INTO symbols VALUES('src/engine.rs', 'fn', 'start_engine', 2, 2);",
        )
        .unwrap();
        drop(conn);

        let report = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(report.index_status, "repospine");
        assert!(!report.partial);
        assert_eq!(report.symbols.len(), 2);
        assert_eq!(report.symbols[0].name, "EngineCore");
        assert_eq!(report.symbols[1].name, "start_engine");

        // Remove index -> safe static fallback finds the same in-scope Rust symbols.
        fs::remove_file(&db).unwrap();
        let fallback = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(fallback.index_status, "fallback");
        assert!(
            fallback
                .symbols
                .iter()
                .any(|s| s.name.contains("EngineCore"))
        );
        assert!(
            fallback
                .symbols
                .iter()
                .any(|s| s.name.contains("start_engine"))
        );
    }

    #[tokio::test]
    async fn outside_root_canary_and_symlinks_never_surface_across_all_paths() {
        let fixture = tempfile::tempdir().unwrap();
        let outside = fixture.path().join("outside");
        let root = fixture.path().join("workspace");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();

        // Synthetic outside-root dummy canary (never real credentials).
        let outside_rs = outside.join("secret_canary.rs");
        fs::write(
            &outside_rs,
            "pub fn outside_canary_never_leak() {}\n// ghp_DUMMY_CANARY_OUTSIDE_999999\n",
        )
        .unwrap();
        let outside_db = outside.join("outside.db");
        {
            let conn = rusqlite::Connection::open(&outside_db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
                 INSERT INTO symbols VALUES('src/lib.rs', 'fn', 'outside_db_canary_symbol', 1, 1);",
            )
            .unwrap();
        }

        // In-scope regular source and README.
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='syn'\nversion='0.1.0'\n",
        )
        .unwrap();
        fs::write(root.join("README.md"), "# Safe Workspace\n").unwrap();
        fs::write(root.join("src/lib.rs"), "pub fn inside_safe_symbol() {}\n").unwrap();

        // Symlinked file, symlinked dir, and symlinked `.codeatlas/context.db`.
        symlink(&outside_rs, root.join("src/linked.rs")).unwrap();
        symlink(&outside, root.join("linked_dir")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();
        symlink(&outside_db, root.join(".codeatlas/context.db")).unwrap();

        // 1. Direct RepoSpineReader
        let rep = RepoSpineReader::new(&root).query_skeleton("", 50).unwrap();
        assert_eq!(rep.index_status, "fallback");
        let text = rep.format_outline();
        assert!(text.contains("inside_safe_symbol"));
        assert!(!text.contains("outside_canary_never_leak"));
        assert!(!text.contains("outside_db_canary_symbol"));
        assert!(!text.contains("DUMMY_CANARY"));

        // 2. Native MCP `repo-spine.outline`
        let state = NativeMcpState::new();
        let mcp = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 50 }),
            &root,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(mcp["ok"], true);
        let mcp_out = mcp["outline"].as_str().unwrap();
        assert!(mcp_out.contains("inside_safe_symbol"));
        assert!(!mcp_out.contains("outside_canary_never_leak"));
        assert!(!mcp_out.contains("outside_db_canary_symbol"));

        // 3. Tier-1 `repo_outline`
        let bot = make_bot(&root, BotRole::CodingBuilder.default_powers());
        let mut policy = Tier1ToolPolicy::for_bot(root.clone(), &bot);
        let t1 = execute_tier1_tool(
            &bot,
            &mut policy,
            &Tier1ToolCall {
                name: "repo_outline".into(),
                arguments: json!({ "limit": 50 }),
            },
            |_, _| PreExecApproval::Allow,
        )
        .await;
        assert!(t1.ok);
        assert!(t1.output.contains("inside_safe_symbol"));
        assert!(!t1.output.contains("outside_canary_never_leak"));
        assert!(!t1.output.contains("outside_db_canary_symbol"));

        // 4. Onboarding light/full + Mission preflight (PR #22 protections intact)
        let light = scan_project_readonly_light(root.to_str().unwrap());
        let full = scan_project_readonly(root.to_str().unwrap());
        assert!(light.repospine_summary.is_none());
        assert!(
            full.repospine_summary
                .as_deref()
                .unwrap_or("")
                .contains("inside_safe_symbol")
        );
        assert!(
            !full
                .repospine_summary
                .as_deref()
                .unwrap_or("")
                .contains("outside_canary_never_leak")
        );
        for mode in MissionMode::ALL {
            let pf = run_ability_preflight(root.to_str().unwrap(), mode.ability()).render_compact();
            assert!(!pf.contains("outside_canary_never_leak"));
            assert!(!pf.contains("DUMMY_CANARY"));
        }
    }

    #[test]
    fn symlink_cycle_terminates_cleanly() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("cycle_repo");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::create_dir_all(root.join("b")).unwrap();
        fs::write(root.join("a/ok.rs"), "pub fn survived_cycle() {}\n").unwrap();
        symlink(&root, root.join("self_loop")).unwrap();
        symlink(root.join("b"), root.join("a/to_b")).unwrap();
        symlink(root.join("a"), root.join("b/to_a")).unwrap();

        let t0 = Instant::now();
        let rep = RepoSpineReader::new(&root).query_skeleton("", 50).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(1));
        assert!(
            rep.symbols
                .iter()
                .any(|s| s.name.contains("survived_cycle"))
        );
        assert!(rep.stats.skipped_entries >= 3);
    }

    #[test]
    fn non_regular_fifo_and_unreadable_entries_never_hang_or_abort() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("fifo_repo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("locked_dir")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();

        fs::write(root.join("src/good.rs"), "pub fn readable_symbol() {}\n").unwrap();
        fs::write(
            root.join("src/locked.rs"),
            "pub fn unreadable_symbol() {}\n",
        )
        .unwrap();
        fs::write(
            root.join("locked_dir/hidden.rs"),
            "pub fn locked_dir_symbol() {}\n",
        )
        .unwrap();

        // FIFO as both a .rs file and as `.codeatlas/context.db`!
        make_fifo(&root.join("src/pipe.rs"));
        make_fifo(&root.join(".codeatlas/context.db"));

        fs::set_permissions(
            root.join("src/locked.rs"),
            fs::Permissions::from_mode(0o000),
        )
        .unwrap();
        fs::set_permissions(root.join("locked_dir"), fs::Permissions::from_mode(0o000)).unwrap();

        let t0 = Instant::now();
        let rep = RepoSpineReader::new(&root).query_skeleton("", 50).unwrap();
        let elapsed = t0.elapsed();

        // Restore permissions so tempdir cleanup succeeds cleanly.
        let _ = fs::set_permissions(
            root.join("src/locked.rs"),
            fs::Permissions::from_mode(0o600),
        );
        let _ = fs::set_permissions(root.join("locked_dir"), fs::Permissions::from_mode(0o700));

        assert!(elapsed < Duration::from_secs(1), "FIFO must never block");
        assert_eq!(rep.index_status, "fallback");
        assert!(
            rep.symbols
                .iter()
                .any(|s| s.name.contains("readable_symbol")),
            "readable sibling must still be scanned"
        );
        assert!(rep.stats.skipped_entries >= 2);
    }

    #[test]
    fn oversized_input_many_files_depth_and_output_budgets_return_partial() {
        // 1. Oversized input file
        let f1 = tempfile::tempdir().unwrap();
        let big = format!(
            "pub fn before_cap() {{}}\n{}pub fn beyond_cap_never_read() {{}}\n",
            " ".repeat(128 * 1024)
        );
        fs::write(f1.path().join("huge.rs"), big).unwrap();
        let rep_big = RepoSpineReader::new(f1.path())
            .query_skeleton("", 50)
            .unwrap();
        assert!(rep_big.partial);
        assert_eq!(rep_big.limit_reason.as_deref(), Some("input_byte_budget"));
        assert!(rep_big.stats.bytes_read <= 32 * 1024);
        assert!(
            rep_big
                .symbols
                .iter()
                .any(|s| s.name.contains("before_cap"))
        );
        assert!(
            !rep_big
                .symbols
                .iter()
                .any(|s| s.name.contains("beyond_cap_never_read"))
        );

        // 2. Many files budget
        let f2 = tempfile::tempdir().unwrap();
        for i in 0..120 {
            fs::write(
                f2.path().join(format!("m_{i:03}.rs")),
                format!("pub fn fn_{i:03}() {{}}\n"),
            )
            .unwrap();
        }
        let limits = RepoSpineLimits {
            max_files: 16,
            ..RepoSpineLimits::default()
        };
        let rep_many = RepoSpineReader::with_limits(f2.path(), limits)
            .query_skeleton("", 200)
            .unwrap();
        assert!(rep_many.partial);
        assert_eq!(rep_many.limit_reason.as_deref(), Some("file_budget"));
        assert!(rep_many.stats.files_read <= 16);

        // 3. Depth budget
        let f3 = tempfile::tempdir().unwrap();
        let deep = f3.path().join("d1/d2/d3/d4/d5/d6/d7/d8");
        fs::create_dir_all(&deep).unwrap();
        fs::write(f3.path().join("d1/shallow.rs"), "pub fn shallow_fn() {}\n").unwrap();
        fs::write(deep.join("deep.rs"), "pub fn too_deep_fn() {}\n").unwrap();
        let rep_deep = RepoSpineReader::new(f3.path())
            .query_skeleton("", 50)
            .unwrap();
        assert!(rep_deep.partial);
        assert_eq!(rep_deep.limit_reason.as_deref(), Some("depth_budget"));
        assert!(
            rep_deep
                .symbols
                .iter()
                .any(|s| s.name.contains("shallow_fn"))
        );
        assert!(
            !rep_deep
                .symbols
                .iter()
                .any(|s| s.name.contains("too_deep_fn"))
        );

        // 4. Output byte budget
        let limits_out = RepoSpineLimits {
            max_output_bytes: 120,
            ..RepoSpineLimits::default()
        };
        let rep_out = RepoSpineReader::with_limits(f2.path(), limits_out)
            .query_skeleton("", 200)
            .unwrap();
        assert!(rep_out.partial);
        assert_eq!(rep_out.limit_reason.as_deref(), Some("output_byte_budget"));
        assert!(rep_out.stats.output_bytes <= 120);
        assert!(
            rep_out
                .format_outline()
                .contains("[partial outline: output_byte_budget]")
        );
    }

    #[test]
    fn malformed_poisoned_oversized_and_disallowed_schema_index_fall_back_safely() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("idx_repo");
        let outside = fixture.path().join("outside.rs");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();
        fs::write(&outside, "pub fn outside_fn() {}\n").unwrap();
        fs::write(root.join("src/app.rs"), "pub fn real_app_fn() {}\n").unwrap();
        symlink(&outside, root.join("src/link.rs")).unwrap();
        let db = root.join(".codeatlas/context.db");

        // Case A: Malformed random bytes
        fs::write(&db, b"NOT_A_VALID_SQLITE_FILE_AT_ALL_1234567890").unwrap();
        let rep_a = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(rep_a.index_status, "fallback");
        assert!(rep_a.symbols.iter().any(|s| s.name.contains("real_app_fn")));

        // Case B: Poisoned provenance (outside/traversal/symlink/nonexistent paths only)
        let _ = fs::remove_file(&db);
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
                 INSERT INTO symbols VALUES('../outside.rs', 'fn', 'escape_fn', 1, 1);
                 INSERT INTO symbols VALUES('/etc/passwd', 'fn', 'abs_fn', 1, 1);
                 INSERT INTO symbols VALUES('src/link.rs', 'fn', 'symlink_fn', 1, 1);
                 INSERT INTO symbols VALUES('src/ghost.rs', 'fn', 'ghost_fn', 1, 1);",
            )
            .unwrap();
        }
        let rep_b = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(rep_b.index_status, "fallback");
        let out_b = rep_b.format_outline();
        assert!(out_b.contains("real_app_fn"));
        assert!(!out_b.contains("escape_fn"));
        assert!(!out_b.contains("abs_fn"));
        assert!(!out_b.contains("symlink_fn"));
        assert!(!out_b.contains("ghost_fn"));

        // Case C: Disallowed VIEW in untrusted DB
        let _ = fs::remove_file(&db);
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE base(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
                 CREATE VIEW symbols AS SELECT * FROM base;
                 INSERT INTO base VALUES('src/app.rs', 'fn', 'view_injected', 1, 1);",
            )
            .unwrap();
        }
        let rep_c = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(rep_c.index_status, "fallback");
        assert!(!rep_c.format_outline().contains("view_injected"));

        // Case D: Valid DB with secret & ANSI control chars gets normalized & redacted
        let _ = fs::remove_file(&db);
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);
                 INSERT INTO symbols VALUES('src/app.rs', 'fn', '\x1b[31mreal_app_fn\x1b[0m ghp_DUMMY_TOKEN_1234567890\nINJECT', 1, 2);",
            )
            .unwrap();
        }
        let rep_d = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert_eq!(rep_d.index_status, "repospine");
        let out_d = rep_d.format_outline();
        assert!(out_d.contains("real_app_fn"));
        assert!(!out_d.contains("DUMMY_TOKEN_1234567890"));
        assert!(!out_d.contains('\x1b'));
        assert!(out_d.contains("[REDACTED]"));

        // Case E: Oversized DB rejected before SQLite open
        let limits = RepoSpineLimits {
            max_index_db_bytes: 512,
            ..RepoSpineLimits::default()
        };
        let rep_e = RepoSpineReader::with_limits(&root, limits)
            .query_skeleton("", 20)
            .unwrap();
        assert_eq!(rep_e.index_status, "fallback");
    }

    #[test]
    fn rename_race_and_cache_identity_isolation() {
        let fixture = tempfile::tempdir().unwrap();
        let outside = fixture.path().join("outside_race.rs");
        fs::write(&outside, "pub fn raced_outside_canary() {}\n").unwrap();

        let root = fixture.path().join("race_repo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/stable.rs"), "pub fn stable_fn() {}\n").unwrap();
        let target = root.join("src/flapping.rs");

        // Concurrent symlink/regular-file swap race.
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let target_bg = target.clone();
        let outside_bg = outside.clone();
        let handle = std::thread::spawn(move || {
            let mut toggle = false;
            while !stop_bg.load(Ordering::Relaxed) {
                let _ = fs::remove_file(&target_bg);
                if toggle {
                    let _ = symlink(&outside_bg, &target_bg);
                } else {
                    let _ = fs::write(&target_bg, "pub fn flapping_local() {}\n");
                }
                toggle = !toggle;
            }
        });

        for _ in 0..40 {
            let rep = RepoSpineReader::new(&root).query_skeleton("", 50).unwrap();
            let out = rep.format_outline();
            assert!(!out.contains("raced_outside_canary"));
            assert!(out.contains("stable_fn"));
        }
        stop.store(true, Ordering::Relaxed);
        handle.join().unwrap();

        // Native MCP cache identity isolation across workspace replacement at same path.
        let slot = fixture.path().join("active_ws");
        let ws_a = fixture.path().join("ws_a");
        let ws_b = fixture.path().join("ws_b");
        fs::create_dir_all(ws_a.join("src")).unwrap();
        fs::create_dir_all(ws_b.join("src")).unwrap();
        fs::write(ws_a.join("src/a.rs"), "pub fn workspace_alpha_fn() {}\n").unwrap();
        fs::write(ws_b.join("src/b.rs"), "pub fn workspace_beta_fn() {}\n").unwrap();
        fs::rename(&ws_a, &slot).unwrap();

        let state = NativeMcpState::new();
        let first = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &slot,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(first["cached"], false);
        assert!(
            first["outline"]
                .as_str()
                .unwrap()
                .contains("workspace_alpha_fn")
        );

        let second = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &slot,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(second["cached"], true);

        // Replace directory at the exact same path with workspace B (different inode).
        fs::rename(&slot, &ws_a).unwrap();
        fs::rename(&ws_b, &slot).unwrap();

        let third = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &slot,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(
            third["cached"], false,
            "new workspace inode must not hit stale cache"
        );
        let out3 = third["outline"].as_str().unwrap();
        assert!(out3.contains("workspace_beta_fn"));
        assert!(!out3.contains("workspace_alpha_fn"));
    }

    #[tokio::test]
    async fn tier1_outline_preserves_authorization_and_redacts_secrets() {
        let fixture = tempfile::tempdir().unwrap();
        fs::create_dir_all(fixture.path().join("src")).unwrap();
        fs::write(
            fixture.path().join("src/secret.rs"),
            "pub fn auth_helper() { /* sk-ant-DUMMY_TIER1_SECRET_123456 */ }\n",
        )
        .unwrap();

        // Bot WITHOUT `read_repo` power must still be denied by existing tool guard.
        let denied_powers = BotPowers {
            read_repo: false,
            ..BotPowers::default()
        };
        let denied_bot = make_bot(fixture.path(), denied_powers);
        let mut denied_policy = Tier1ToolPolicy::for_bot(fixture.path().to_path_buf(), &denied_bot);
        let denied = execute_tier1_tool(
            &denied_bot,
            &mut denied_policy,
            &Tier1ToolCall {
                name: "repo_outline".into(),
                arguments: json!({ "limit": 20 }),
            },
            |_, _| PreExecApproval::Allow,
        )
        .await;
        assert!(!denied.ok);
        assert!(denied.blocked_by_approval);

        // Bot WITH `read_repo` gets normalized, redacted outline.
        let allowed_bot = make_bot(fixture.path(), BotRole::CodingBuilder.default_powers());
        let mut allowed_policy =
            Tier1ToolPolicy::for_bot(fixture.path().to_path_buf(), &allowed_bot);
        let allowed = execute_tier1_tool(
            &allowed_bot,
            &mut allowed_policy,
            &Tier1ToolCall {
                name: "repo_outline".into(),
                arguments: json!({ "limit": 20 }),
            },
            |_, _| PreExecApproval::Allow,
        )
        .await;
        assert!(allowed.ok);
        assert!(allowed.output.contains("auth_helper"));
        assert!(!allowed.output.contains("DUMMY_TIER1_SECRET_123456"));
    }

    #[test]
    fn clean_cancellation_stops_promptly() {
        let fixture = tempfile::tempdir().unwrap();
        for i in 0..40 {
            fs::write(
                fixture.path().join(format!("f_{i:02}.rs")),
                format!("pub fn cancel_fn_{i:02}() {{}}\n"),
            )
            .unwrap();
        }
        let cancel = AtomicBool::new(true);
        let rep = RepoSpineReader::new(fixture.path())
            .query_skeleton_cancellable("", 50, &cancel)
            .unwrap();
        assert!(rep.partial);
        assert_eq!(rep.limit_reason.as_deref(), Some("cancelled"));
        assert_eq!(rep.stats.files_read, 0);
        assert!(rep.symbols.is_empty());
    }

    #[test]
    fn sqlite_generated_column_bomb_and_vm_budget_fail_closed() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("sql_bomb_repo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();
        fs::write(root.join("src/ok.rs"), "pub fn safe_fallback_fn() {}\n").unwrap();
        let db = root.join(".codeatlas/context.db");

        // 1. Generated VIRTUAL column bomb: passes plain `CREATE TABLE` text check, but must be
        // rejected by `pragma_table_xinfo` before any SELECT evaluates the expression.
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(
                     file_path TEXT,
                     kind TEXT,
                     name TEXT GENERATED ALWAYS AS (replace(hex(zeroblob(10000000)), '00', 'AAAA')) VIRTUAL,
                     start_line INT,
                     end_line INT
                 );
                 INSERT INTO symbols(file_path, kind, start_line, end_line) VALUES('src/ok.rs', 'fn', 1, 1);",
            )
            .unwrap();
        }
        let t0 = Instant::now();
        let rep = RepoSpineReader::new(&root).query_skeleton("", 20).unwrap();
        assert!(t0.elapsed() < Duration::from_secs(1));
        assert_eq!(rep.index_status, "fallback");
        assert!(
            rep.symbols
                .iter()
                .any(|s| s.name.contains("safe_fallback_fn"))
        );

        // 2. Large table scan with non-matching filter: enforces SQLite progress_handler VM-step
        // budget during query execution (before any row is returned) and falls back cleanly.
        let _ = fs::remove_file(&db);
        {
            let mut conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);",
            )
            .unwrap();
            let tx = conn.transaction().unwrap();
            {
                let mut stmt = tx
                    .prepare("INSERT INTO symbols VALUES('src/ok.rs', 'fn', ?1, 1, 1)")
                    .unwrap();
                for i in 0..18_000 {
                    stmt.execute([format!("sym_{i:05}_padding_for_vm_scan")])
                        .unwrap();
                }
            }
            tx.commit().unwrap();
        }
        let t1 = Instant::now();
        let rep_vm = RepoSpineReader::new(&root)
            .query_skeleton("definitely_missing_needle_xyz", 20)
            .unwrap();
        assert!(
            t1.elapsed() < Duration::from_millis(500),
            "SQLite progress_handler must cap query execution work promptly"
        );
        // Either bounded repospine or safe fallback, never a hang.
        assert!(matches!(
            rep_vm.index_status.as_str(),
            "repospine" | "fallback"
        ));
    }

    #[test]
    fn sqlite_mid_query_cancellation_aborts_without_returning_data() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("sql_cancel_repo");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join(".codeatlas")).unwrap();
        fs::write(
            root.join("src/ok.rs"),
            "pub fn should_not_leak_on_cancel() {}\n",
        )
        .unwrap();
        let db = root.join(".codeatlas/context.db");
        {
            let mut conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE symbols(file_path TEXT, kind TEXT, name TEXT, start_line INT, end_line INT);",
            )
            .unwrap();
            let tx = conn.transaction().unwrap();
            {
                let mut stmt = tx
                    .prepare("INSERT INTO symbols VALUES('src/ok.rs', 'fn', ?1, 1, 1)")
                    .unwrap();
                for i in 0..15_000 {
                    stmt.execute([format!("indexed_symbol_{i:05}")]).unwrap();
                }
            }
            tx.commit().unwrap();
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_bg = Arc::clone(&cancel);
        let trigger = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2));
            cancel_bg.store(true, Ordering::Relaxed);
        });
        let rep = RepoSpineReader::new(&root)
            .query_skeleton_cancellable("zzzz_unlikely_match", 20, &cancel)
            .unwrap();
        trigger.join().unwrap();

        if rep.limit_reason.as_deref() == Some("cancelled") {
            assert!(rep.partial);
            assert!(
                rep.symbols.is_empty(),
                "cancelled query must not leak symbols"
            );
        }
    }

    #[test]
    fn revoked_file_and_root_permissions_invalidate_native_mcp_cache() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("revoke_repo");
        fs::create_dir_all(root.join("src")).unwrap();
        let secret_file = root.join("src/secret.rs");
        let public_file = root.join("src/public.rs");
        fs::write(&secret_file, "pub fn revoked_secret_fn() {}\n").unwrap();
        fs::write(&public_file, "pub fn public_stay_fn() {}\n").unwrap();

        let state = NativeMcpState::new();
        let first = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &root,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(first["ok"], true);
        assert_eq!(first["cached"], false);
        assert!(
            first["outline"]
                .as_str()
                .unwrap()
                .contains("revoked_secret_fn")
        );

        // Warm cache hit when unchanged.
        let second = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &root,
            None,
            &state,
        )
        .unwrap();
        assert_eq!(second["cached"], true);

        // Revoke read permission on `src/secret.rs`: cache MUST invalidate immediately.
        fs::set_permissions(&secret_file, fs::Permissions::from_mode(0o000)).unwrap();
        let after_file_revoke = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &root,
            None,
            &state,
        )
        .unwrap();
        let _ = fs::set_permissions(&secret_file, fs::Permissions::from_mode(0o600));

        assert_eq!(
            after_file_revoke["cached"], false,
            "chmod 000 on cached file must invalidate outline cache"
        );
        let out = after_file_revoke["outline"].as_str().unwrap();
        assert!(out.contains("public_stay_fn"));
        assert!(
            !out.contains("revoked_secret_fn"),
            "revoked file must not be returned from stale cache"
        );

        // Revoke read/exec permission on root itself: MUST fail closed, never serve cache.
        fs::set_permissions(&root, fs::Permissions::from_mode(0o000)).unwrap();
        let after_root_revoke = execute_native_sync(
            "repo-spine.outline",
            &json!({ "max_entries": 20 }),
            &root,
            None,
            &state,
        )
        .unwrap();
        let _ = fs::set_permissions(&root, fs::Permissions::from_mode(0o700));
        assert_eq!(after_root_revoke["ok"], false);
        assert_eq!(after_root_revoke["error"], "invalid_workspace");
    }

    #[test]
    fn mcp_tool_guard_enforces_read_repo_power_for_repo_spine() {
        use quel_core::runtime::{ToolGuardDecision, guard_tool_call_for_bot};

        let fixture = tempfile::tempdir().unwrap();
        let denied_bot = make_bot(
            fixture.path(),
            BotPowers {
                read_repo: false,
                ..BotPowers::default()
            },
        );
        for tool in ["repo-spine.outline", "repo_outline", "repo-spine"] {
            assert!(
                matches!(
                    guard_tool_call_for_bot(&denied_bot, tool, None),
                    ToolGuardDecision::PermissionDenied { .. }
                ),
                "tool `{tool}` must be denied when read_repo=false"
            );
        }

        let allowed_bot = make_bot(fixture.path(), BotRole::CodingBuilder.default_powers());
        for tool in ["repo-spine.outline", "repo_outline"] {
            assert!(
                matches!(
                    guard_tool_call_for_bot(&allowed_bot, tool, None),
                    ToolGuardDecision::Allowed
                ),
                "tool `{tool}` must be allowed when read_repo=true"
            );
        }
    }
}
