pub mod archetypes;
pub mod brand;
pub mod grounding;
pub mod modes;
pub mod planner;
pub mod product_context;
pub mod render;
pub mod storyboard;

pub use archetypes::{ArchetypeSpec, all as all_archetypes, load as load_archetype};
pub use brand::{
    BrandColors, BrandFonts, CaptionMode, ProjectBrandFile, ResolvedStyleTokens, StyleKitId,
    load_project_brand, safe_font_family, safe_hex, style_kit_defaults,
};
pub use grounding::{
    BANNED_STOCK_TROPES, PRODUCT_RELEVANCE_MIN_RATIO, ProductRelevance,
    assign_layouts, editorial_prompt_violation, enforce_product_relevance,
    fit_scene_durations, route_visual_type, screen_editorial_prompt,
};
pub use planner::{
    DirectorLlmConfig, VIDEO_PLANNER_UNAVAILABLE_MSG, VideoDirectorPlan, VideoPlannerRoute,
    build_director_chat_prompt, build_director_retry_prompt, build_director_system_prompt,
    build_director_system_prompt_for_blueprint, build_director_user_prompt,
    check_showcase_capture_commands, choose_video_planner_route, detect_git_origin_url,
    execute_director_captures, normalize_git_remote_url, parse_director_plan_json,
    plan_video_with_llm, save_failed_director_plan, validate_director_reply,
};
pub use storyboard::{
    BANNED_META_PROMPT_PHRASES, BoundaryRow, CompareSide, MetricInput, Scene, SceneKind,
    SceneLayout, SpotlightCard, Storyboard, TtsProvider, VideoMode, VisualType,
    check_meta_prompt_narration,
};
pub use modes::{
    AudioPolicy, ModeBlueprint, SafeZones, all_builtin_blueprints,
    auto_repair_storyboard_for_blueprint, blueprint_id_for_mode, load_blueprint,
    mode_skips_cli_capture, resolve_mode_alias, validate_storyboard_against_blueprint,
    video_mode_for_blueprint,
};
pub use product_context::{
    BrandPalette, ProductContext, ProductContextInput, ProductMetric, ProductType,
    build_product_context,
};
pub use render::{
    BrandKit, RenderEvent, RenderEventCallback, RenderOptions, RenderProgress, RenderReport,
    RenderScene, RenderStage, RenderTimeline, SCENE_TAIL_PAD_SEC, render_storyboard,
    render_storyboard_with_progress,
};
