//! LLM Video Director Planner for all 3 modes (`marketing`, `technical`, `presenter`).
//!
//! Replaces the old mechanical sentence-splitter so raw user prompt instructions,
//! resolution specs (`1080p`, `30fps`), or driver names (`TerminalDriver`) never
//! leak into spoken narration or captions.

use crate::studio::capture::{
    AbortFlag, CaptureApproval, CapturePlan, CaptureStep, CaptureTargetType, ShotEntry,
    driver_for,
};
use crate::video::product_context::ProductContext;
use crate::video::storyboard::{Storyboard, VideoMode, check_meta_prompt_narration};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DirectorLlmConfig {
    pub endpoint: String,
    pub api_key: Option<String>,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawCaptureItem {
    pub id: String,
    #[serde(default = "default_capture_type")]
    pub target_type: String,
    #[serde(default)]
    pub app_command: Vec<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub window: Option<String>,
    #[serde(default)]
    pub steps: Vec<CaptureStep>,
    #[serde(default)]
    pub min_duration_s: Option<f64>,
}

fn default_capture_type() -> String {
    "terminal".to_string()
}

#[derive(Debug, Clone)]
pub struct VideoDirectorPlan {
    pub capture_plan: Vec<CapturePlan>,
    pub storyboard: Storyboard,
}

pub fn build_director_system_prompt(mode: VideoMode) -> String {
    let bp_id = crate::video::modes::blueprint_id_for_mode(mode);
    let bp_json = crate::video::modes::load_blueprint(bp_id, None)
        .ok()
        .and_then(|bp| serde_json::to_string_pretty(&bp).ok())
        .unwrap_or_default();
    let mode_visuals = match mode {
        VideoMode::Marketing => {
            "Use distinct visual_type values: title_hook, sprawl_collapse_diagram, captured_video_zoom, live_tui_mockup, metric_chart, kinetic_cta."
        }
        VideoMode::Technical => {
            "Use distinct visual_type values: title_hook, captured_video_zoom, boundary_matrix (with boundary_rows), yaml_code_card (with code_snippet + steps), scorecard_5row (with boundary_rows)."
        }
        VideoMode::Presenter => {
            "Use distinct visual_type values: title_hook, presenter_with_side_callouts (with callout_pills), compare_split_card (with compare_left + compare_right), step_flow_diagram (with steps), spotlight_card_row (with cards)."
        }
    };
    format!(
        "You are Quel's Video Director Planner. Output ONLY a single JSON object with keys `capture_plan` (array of concrete CLI/web/desktop captures to run BEFORE rendering) and `storyboard` (strictly following the ModeBlueprint below).\n\
         Rules:\n\
         1. Spoken `voiceover` and `caption` must be natural human narration ONLY. NEVER copy raw prompt instructions, resolution specs (1080p, 30fps), or internal driver names (TerminalDriver, WebDriver, Playwright DOM QA, PRODUCT GROUNDING, SCENE-BY-SCENE).\n\
         2. Every non-end-card scene must use a distinct `visual_type` and non-repeating consecutive `layout` with real structured payload data.\n\
         3. {mode_visuals}\n\
         4. Always obey `slot_skeleton`, `allowed_primitives`, `banned_primitives`, `min_sec`, `max_sec`, and `max_beat_sec`.\n\n\
         ModeBlueprint:\n{bp_json}"
    )
}

pub fn build_director_user_prompt(
    user_prompt: &str,
    mode: VideoMode,
    product_ctx: &ProductContext,
) -> String {
    let features = product_ctx.feature_names.join(", ");
    let metrics = product_ctx
        .metrics
        .iter()
        .take(6)
        .map(|m| format!("{}: {}", m.label, m.value))
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "User request:\n{user_prompt}\n\n\
         Target mode: {}\n\
         Product name: {}\n\
         Repo URL: {}\n\
         Features: {features}\n\
         Metrics: {metrics}\n\
         Return valid JSON only.",
        mode.as_str(),
        product_ctx.brand_name,
        product_ctx.repo_url.as_deref().unwrap_or("none")
    )
}

fn extract_json_object(raw: &str) -> Result<&str> {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end > start
    {
        return Ok(&trimmed[start..=end]);
    }
    bail!("LLM Video Director did not return a JSON object")
}

/// Parse and validate a Video Director JSON response for any of the 3 modes.
pub fn parse_director_plan_json(
    raw: &str,
    mode: VideoMode,
    project_dir: &Path,
) -> Result<VideoDirectorPlan> {
    let json_slice = extract_json_object(raw)?;
    let parsed: serde_json::Value =
        serde_json::from_str(json_slice).context("invalid Video Director JSON payload")?;
    let mut sb_val = parsed
        .get("storyboard")
        .cloned()
        .context("Video Director JSON missing `storyboard` field")?;
    if let Some(obj) = sb_val.as_object_mut() {
        obj.entry("archetype".to_string())
            .or_insert_with(|| serde_json::Value::String("product_launch".into()));
    }
    let mut storyboard: Storyboard =
        serde_json::from_value(sb_val).context("invalid `storyboard` in director plan")?;
    storyboard.mode = Some(mode);
    if storyboard.scenes.len() < 2 {
        bail!("Video Director returned fewer than 2 scenes");
    }
    let meta_violations = check_meta_prompt_narration(&storyboard);
    if !meta_violations.is_empty() {
        bail!(
            "Meta-prompt guard rejected generated storyboard:\n  - {}",
            meta_violations.join("\n  - ")
        );
    }

    let shots_dir = project_dir.join(".quel/media/shots");
    let mut capture_plan = Vec::new();
    if let Some(items) = parsed.get("capture_plan").and_then(|v| v.as_array()) {
        for item_val in items {
            let item: RawCaptureItem = serde_json::from_value(item_val.clone())
                .context("invalid item in `capture_plan`")?;
            let target_type = match item.target_type.trim().to_ascii_lowercase().as_str() {
                "web" | "webdriver" | "browser" => CaptureTargetType::Web,
                "desktop" | "gui" => CaptureTargetType::Desktop,
                _ => CaptureTargetType::Terminal,
            };
            capture_plan.push(CapturePlan {
                id: item.id,
                target_type,
                shots_dir: shots_dir.clone(),
                app_command: item.app_command,
                url: item.url,
                steps: item.steps,
                window: item.window,
                input_actions: Vec::new(),
                output_path: None,
                manual_guided: false,
                min_duration_s: item.min_duration_s,
                terminal_cols: None,
                terminal_rows: None,
            });
        }
    }
    Ok(VideoDirectorPlan {
        capture_plan,
        storyboard,
    })
}

/// Plan a video storyboard + capture plan using the configured LLM endpoint.
/// Fails cleanly if no LLM is configured/reachable (never falls back to slicing raw prompt text).
pub async fn plan_video_with_llm(
    user_prompt: &str,
    mode: VideoMode,
    project_dir: &Path,
    product_ctx: &ProductContext,
    llm: Option<&DirectorLlmConfig>,
) -> Result<VideoDirectorPlan> {
    let Some(cfg) = llm else {
        bail!(
            "No LLM model is configured for Video Director planning. Select a model in /providers or pass an explicit storyboard.json path."
        );
    };
    let blueprint = crate::video::modes::load_blueprint(
        crate::video::modes::blueprint_id_for_mode(mode),
        Some(project_dir),
    )?;
    let sys = build_director_system_prompt(mode);
    let user = build_director_user_prompt(user_prompt, mode, product_ctx);
    let mut messages = vec![
        serde_json::json!({ "role": "system", "content": sys }),
        serde_json::json!({ "role": "user", "content": user }),
    ];
    let mut last_err = String::new();
    for attempt in 0..2 {
        let body = serde_json::json!({
            "model": cfg.model,
            "messages": messages,
            "temperature": if attempt == 0 { 0.3 } else { 0.1 },
            "response_format": { "type": "json_object" }
        });
        let mut req = crate::http::shared_http_client()
            .post(&cfg.endpoint)
            .json(&body);
        if let Some(key) = cfg.api_key.as_deref().filter(|k| !k.trim().is_empty()) {
            req = req.bearer_auth(key);
        }
        let resp = req
            .send()
            .await
            .with_context(|| format!("Video Director LLM request failed ({})", cfg.endpoint))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            bail!("Video Director LLM returned {status}: {}", text.chars().take(240).collect::<String>());
        }
        let payload: serde_json::Value = resp
            .json()
            .await
            .context("Video Director LLM returned invalid JSON envelope")?;
        let content = payload
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .or_else(|| payload.pointer("/message/content").and_then(|v| v.as_str()))
            .context("Video Director LLM response missing message content")?;
        match parse_director_plan_json(content, mode, project_dir) {
            Ok(plan) => {
                let errs = crate::video::modes::validate_storyboard_against_blueprint(
                    &plan.storyboard,
                    &blueprint,
                );
                if errs.is_empty() {
                    return Ok(plan);
                }
                last_err = errs.join("; ");
            }
            Err(err) => {
                last_err = format!("{err:#}");
            }
        }
        if attempt == 0 {
            messages.push(serde_json::json!({ "role": "assistant", "content": content }));
            messages.push(serde_json::json!({
                "role": "user",
                "content": format!("Validation failed:\n{last_err}\nFix every error and return valid JSON only.")
            }));
        }
    }
    bail!("Video Director plan failed blueprint validation after retry: {last_err}")
}

/// Execute automated CLI/web capture plans before rendering, writing `shots/manifest.json`.
/// Desktop captures are NOT auto-executed without explicit user approval in `/dev-studio`.
pub async fn execute_director_captures(
    plans: &[CapturePlan],
    abort: &AbortFlag,
) -> Result<(Vec<ShotEntry>, Vec<CapturePlan>)> {
    let mut captured = Vec::new();
    let mut needs_approval = Vec::new();
    for plan in plans {
        if abort.is_triggered() {
            bail!("Capture aborted before completing capture_plan");
        }
        if plan.target_type == CaptureTargetType::Desktop {
            needs_approval.push(plan.clone());
            continue;
        }
        std::fs::create_dir_all(&plan.shots_dir)?;
        let approval = CaptureApproval::grant(plan);
        let driver = driver_for(plan.target_type);
        let entries = driver.capture(plan, &approval, abort).await?;
        captured.extend(entries);
    }
    Ok((captured, needs_approval))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_director_plan_json_for_all_three_modes() {
        let samples = [
            (
                VideoMode::Marketing,
                r#"```json
                {
                  "capture_plan": [
                    { "id": "cli-demo", "target_type": "terminal", "app_command": ["quel", "--demo"], "min_duration_s": 3.0 }
                  ],
                  "storyboard": {
                    "title": "Quel Launch",
                    "scenes": [
                      { "id": "s1", "kind": "hook", "headline": "One terminal.", "voiceover": "Run ten agents in one lightweight terminal.", "visual_type": "sprawl_collapse_diagram" },
                      { "id": "s2", "kind": "end_card", "headline": "Try Quel.", "voiceover": "Explore the repository today." }
                    ]
                  }
                }
                ```"#,
            ),
            (
                VideoMode::Technical,
                r#"{
                  "capture_plan": [
                    { "id": "warden-doc", "target_type": "terminal", "app_command": ["warden", "doctor"] }
                  ],
                  "storyboard": {
                    "title": "Warden Deep Dive",
                    "scenes": [
                      {
                        "id": "s1",
                        "kind": "beat",
                        "headline": "Hard boundaries.",
                        "voiceover": "Warden enforces allow and deny policies in the kernel.",
                        "visual_type": "boundary_matrix",
                        "boundary_rows": [{ "label": "~/.ssh", "status": "DENIED", "detail": "masked" }]
                      },
                      {
                        "id": "s2",
                        "kind": "beat",
                        "headline": "Declarative policy.",
                        "voiceover": "Policies live in a single reviewed YAML file.",
                        "visual_type": "yaml_code_card",
                        "code_snippet": "network:\n  allow: [api.github.com]"
                      },
                      {
                        "id": "s3",
                        "kind": "end_card",
                        "headline": "Audit ready.",
                        "voiceover": "Verify every run locally."
                      }
                    ]
                  }
                }"#,
            ),
            (
                VideoMode::Presenter,
                r#"{
                  "capture_plan": [],
                  "storyboard": {
                    "title": "Quel Presenter",
                    "scenes": [
                      {
                        "id": "s1",
                        "kind": "hook",
                        "headline": "Meet Quel.",
                        "voiceover": "Here is how your agent team stays isolated.",
                        "visual_type": "presenter_with_side_callouts",
                        "callout_pills": ["Local-first", "Zero cloud"]
                      },
                      {
                        "id": "s2",
                        "kind": "beat",
                        "headline": "Before vs after.",
                        "voiceover": "Compare scattered tabs with one shared thread.",
                        "visual_type": "compare_split_card",
                        "compare_left": { "title": "Before", "items": ["5 tabs"] },
                        "compare_right": { "title": "After", "items": ["1 binary"] }
                      },
                      { "id": "s3", "kind": "end_card", "headline": "Get started.", "voiceover": "Run Quel tonight." }
                    ]
                  }
                }"#,
            ),
        ];

        for (mode, json) in samples {
            let plan = parse_director_plan_json(json, mode, Path::new("/tmp/proj"))
                .expect("valid director JSON must parse");
            assert_eq!(plan.storyboard.mode, Some(mode));
            assert!(plan.storyboard.scenes.len() >= 2);
        }
    }

    #[test]
    fn meta_prompt_guard_rejects_raw_prompt_instructions() {
        let bad = r#"{
          "capture_plan": [],
          "storyboard": {
            "title": "Bad",
            "scenes": [
              { "id": "s1", "kind": "hook", "headline": "H", "voiceover": "Render in 1080p 30fps using TerminalDriver." },
              { "id": "s2", "kind": "end_card", "headline": "End", "voiceover": "Bye." }
            ]
          }
        }"#;
        let err = parse_director_plan_json(bad, VideoMode::Technical, Path::new("/tmp"))
            .expect_err("meta-prompt phrases must be rejected");
        let msg = format!("{err:#}");
        assert!(msg.contains("1080p"));
        assert!(msg.contains("30fps"));
        assert!(msg.contains("terminaldriver"));
    }

    #[tokio::test]
    async fn planner_fails_cleanly_without_llm_config() {
        let ctx = crate::video::product_context::build_product_context(
            &crate::video::product_context::ProductContextInput {
                project_dir: std::path::PathBuf::from("/tmp"),
                shots_dir: std::path::PathBuf::from("/tmp"),
                brand_override: Some("Warden".into()),
                target_url: None,
                palette: None,
                extra_metrics: Vec::new(),
            },
        )
        .expect("product context");
        let err = plan_video_with_llm("make a video", VideoMode::Technical, Path::new("/tmp"), &ctx, None)
            .await
            .expect_err("must refuse mechanical prompt slicing when no LLM is configured");
        assert!(format!("{err:#}").contains("/providers"));
    }
}
