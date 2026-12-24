pub mod archetypes;
pub mod avatar;
pub mod brand;
pub mod frame;
pub mod grounding;
pub mod linter;
pub mod local_tts;
pub mod modes;
pub mod planner;
pub mod product_context;
pub mod render;
pub mod storyboard;
pub mod tts;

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
pub use linter::{CHECK_NAMES, LintFailure, LintReport, check_frames};
pub use product_context::{
    BrandPalette, ProductContext, ProductContextInput, ProductMetric, ProductType,
    build_product_context,
};
pub use render::{
    BrandKit, QaFailure, QaReport, RenderEvent, RenderEventCallback, RenderOptions, RenderProgress,
    RenderReport, RenderScene, RenderStage, RenderTimeline, SCENE_TAIL_PAD_SEC, render_storyboard,
    render_storyboard_with_progress,
};
pub use planner::{
    DirectorLlmConfig, VideoDirectorPlan, build_director_system_prompt, build_director_user_prompt,
    execute_director_captures, parse_director_plan_json, plan_video_with_llm,
};
pub use storyboard::{
    BANNED_META_PROMPT_PHRASES, BoundaryRow, CompareSide, MetricInput, Scene, SceneKind,
    SceneLayout, SpotlightCard, Storyboard, TtsProvider, VideoMode, VisualType,
    check_meta_prompt_narration,
};
pub use modes::{
    AudioPolicy, ModeBlueprint, SafeZones, all_builtin_blueprints, blueprint_id_for_mode,
    load_blueprint, resolve_mode_alias, validate_storyboard_against_blueprint,
};
pub use local_tts::{
    LocalTtsBackend, TtsLexicon, detect_local_tts, load_alignment, load_tts_lexicon,
    normalize_tts_text, normalize_tts_text_with_lexicon, split_sentences, synthesize_scene_voice,
};
pub use tts::{CaptionBeat, WordTiming, build_caption_beats, ffprobe_duration_sec, word_timings};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_beats_are_bounded_for_vertical_aspect() {
        let beats = build_caption_beats(
            "Quel locks every scene to the measured voice clip and keeps captions to two short lines.",
            4.2,
            "9:16",
            3.0,
        );
        assert!(!beats.is_empty());
        for beat in &beats {
            assert!(beat.lines.len() <= 2);
            for line in &beat.lines {
                assert!(line.chars().count() <= 26, "vertical line too long: {line}");
            }
        }
        assert!((beats.last().unwrap().end - 4.2).abs() < 1e-6);
    }
}
