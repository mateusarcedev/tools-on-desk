use crate::domain::creative::{GradientPlan, GradientStopPlan, ShadowPlan};
use crate::domain::{
    CreativeSkill, MotionAnimation, MotionAudioTrack, MotionComposition, MotionLayer, MotionScene,
};
use crate::engines::SkillManager;
use crate::engines::nvidia::{NVIDIA_CHAT_BASE_URL, NVIDIA_KEY_SECRET_NAME};
use crate::error::{AppError, AppResult};
use crate::utils::vault::SecureVault;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Structured output from the Motion Director - the creative plan
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionDirectorPlan {
    pub project: MotionProjectPlan,
    pub scenes: Vec<ScenePlan>,
    pub audio: Option<AudioPlan>,
    pub metadata: PlanMetadata,
    /// What came from the user vs. what the planner proposed (M16). Defaulted for old plans.
    #[serde(default)]
    pub brief_fidelity: BriefFidelity,
}

/// Separates user facts from creative suggestions so nothing commercial is invented as a fact.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BriefFidelity {
    /// Facts taken verbatim from the briefing.
    #[serde(default)]
    pub facts_used: Vec<String>,
    /// Creative proposals NOT provided by the user (need approval).
    #[serde(default)]
    pub suggestions: Vec<String>,
    /// Information the planner needs from the user.
    #[serde(default)]
    pub open_questions: Vec<String>,
    /// Assets the planner would like but that are not approved yet.
    #[serde(default)]
    pub asset_requests: Vec<String>,
    /// On-screen claims (prices, discounts, numbers, guarantees...) not found in the briefing,
    /// detected after planning. Must be empty or explicitly approved before composing.
    #[serde(default)]
    pub unverified_claims: Vec<UnverifiedClaim>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UnverifiedClaim {
    pub scene_id: String,
    pub layer_id: String,
    pub text: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionProjectPlan {
    pub title: String,
    pub concept: String,
    pub style: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    pub background_color: String,
    pub color_palette: Vec<String>,
    pub typography: TypographyPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypographyPlan {
    pub primary_font: String,
    pub secondary_font: String,
    pub heading_size: f32,
    pub body_size: f32,
    pub accent_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenePlan {
    pub id: String,
    pub order: u32,
    pub title: String,
    pub duration_sec: f32,
    pub start_time: f32,
    pub description: String,
    pub visual_cue: String,
    #[serde(default)]
    pub narration: Option<String>,
    pub camera_movement: Option<String>,
    pub layers: Vec<LayerPlan>,
    pub transition_in: Option<TransitionPlan>,
    pub transition_out: Option<TransitionPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerPlan {
    pub id: String,
    pub layer_type: LayerType,
    pub name: String,
    pub content: String, // text content or asset path
    pub asset_id: Option<String>,
    pub start_time: f32,
    pub duration_sec: f32,
    pub transform: TransformPlan,
    pub style: StylePlan,
    pub animation: Option<AnimationPlan>,
    pub z_index: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_data: Option<serde_json::Value>,
}

/// Component ids of the public `@technomanceer/motion-core` 1.1.1 catalog (kebab-case).
/// Source of truth: `listMotionComponents()` of the managed runtime.
pub const MOTION_CORE_COMPONENT_IDS: [&str; 8] = [
    "animated-counter",
    "animated-ranking",
    "comparison-panel",
    "timeline-sequence",
    "progress-gauge",
    "kinetic-text-reveal",
    "image-reveal",
    "data-callout",
];

/// Legacy canvas component ids (lowercase), still rendered by the canvas preview and the
/// legacy WebRenderer. Used only to read old projects; never produced for new ones.
pub const LEGACY_COMPONENT_IDS: [&str; 12] = [
    "animatedgrid",
    "animatedarray",
    "animatedchart",
    "progresscounter",
    "animatedbar",
    "diagramnode",
    "animatedconnector",
    "featurecard",
    "screenshotshowcase",
    "logoreveal",
    "shapereveal",
    "comparisonchart",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentSource {
    /// `component_type` was set on the plan and is a known id.
    Explicit,
    /// `component_type` was set but is not in any known catalog; kept untouched.
    ExplicitUnknown,
    /// No explicit value; a legacy id was inferred deterministically.
    LegacyInferred,
    /// No explicit value and nothing (or more than one thing) could be inferred.
    Unresolved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedComponent {
    pub id: Option<String>,
    pub source: ComponentSource,
    pub diagnostic: Option<String>,
}

/// Resolves the effective `component_type` of a layer.
///
/// Contract:
/// 1. An explicit value is always kept: MOTION Core ids as written, legacy ids normalized to
///    lowercase, unknown ids preserved verbatim (with a diagnostic) so the renderer can raise a
///    structured error instead of the component being silently dropped.
/// 2. An explicit value is never replaced by an inference.
/// 3. Without an explicit value, legacy inference applies, in this order:
///    - `LayerType::Chart` -> `animatedchart`, `LayerType::Screenshot` -> `screenshotshowcase`;
///    - the layer *name* split on whitespace, `_`, `-` and `.`: a word equal (case-insensitive)
///      to exactly one legacy id selects it. Zero matches stay unresolved; several different
///      matches are ambiguous and stay unresolved with a diagnostic.
///    Layer content is never used (too ambiguous).
pub fn resolve_component_type(plan: &LayerPlan) -> ResolvedComponent {
    if let Some(explicit) = plan
        .component_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if MOTION_CORE_COMPONENT_IDS.contains(&explicit) {
            return ResolvedComponent {
                id: Some(explicit.to_string()),
                source: ComponentSource::Explicit,
                diagnostic: None,
            };
        }
        let lowered = explicit.to_lowercase();
        if LEGACY_COMPONENT_IDS.contains(&lowered.as_str()) {
            return ResolvedComponent {
                id: Some(lowered),
                source: ComponentSource::Explicit,
                diagnostic: None,
            };
        }
        return ResolvedComponent {
            id: Some(explicit.to_string()),
            source: ComponentSource::ExplicitUnknown,
            diagnostic: Some(format!(
                "component_type \"{}\" não existe nos catálogos MOTION Core 1.1.1 nem legado; valor preservado e o renderizador reportará o erro.",
                explicit
            )),
        };
    }

    match plan.layer_type {
        LayerType::Chart => {
            return ResolvedComponent {
                id: Some("animatedchart".into()),
                source: ComponentSource::LegacyInferred,
                diagnostic: None,
            };
        }
        LayerType::Screenshot => {
            return ResolvedComponent {
                id: Some("screenshotshowcase".into()),
                source: ComponentSource::LegacyInferred,
                diagnostic: None,
            };
        }
        _ => {}
    }

    let mut matches: Vec<&'static str> = Vec::new();
    for word in plan
        .name
        .split(|c: char| c.is_whitespace() || matches!(c, '_' | '-' | '.'))
        .filter(|word| !word.is_empty())
    {
        let word = word.to_lowercase();
        if let Some(id) = LEGACY_COMPONENT_IDS.iter().find(|id| **id == word) {
            if !matches.contains(id) {
                matches.push(id);
            }
        }
    }
    match matches.as_slice() {
        [single] => ResolvedComponent {
            id: Some((*single).to_string()),
            source: ComponentSource::LegacyInferred,
            diagnostic: None,
        },
        [] => ResolvedComponent {
            id: None,
            source: ComponentSource::Unresolved,
            diagnostic: None,
        },
        several => ResolvedComponent {
            id: None,
            source: ComponentSource::Unresolved,
            diagnostic: Some(format!(
                "nome ambíguo: corresponde a vários componentes legados ({}); nenhum tipo foi inferido.",
                several.join(", ")
            )),
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerType {
    Text,
    Image,
    Video,
    Shape,
    Gradient,
    Svg,
    Icon,
    Screenshot,
    Chart,
    Group,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformPlan {
    pub x: f32,        // 0.0 - 1.0 (relative to width)
    pub y: f32,        // 0.0 - 1.0 (relative to height)
    pub width: f32,    // 0.0 - 1.0
    pub height: f32,   // 0.0 - 1.0
    pub rotation: f32, // degrees
    pub scale: f32,
    pub opacity: f32,
    pub anchor_x: f32, // 0.0 - 1.0
    pub anchor_y: f32, // 0.0 - 1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StylePlan {
    pub color: String,
    pub background_color: Option<String>,
    pub font_size: Option<f32>,
    pub font_family: Option<String>,
    pub font_weight: Option<String>,
    pub text_align: Option<String>,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub border_radius: Option<f32>,
    pub border_width: Option<f32>,
    pub border_color: Option<String>,
    pub shadow: Option<ShadowPlan>,
    pub gradient: Option<GradientPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationPlan {
    pub tracks: Vec<AnimationTrack>,
    pub preset: Option<String>, // "fade_in", "slide_up", "zoom_in", "bounce", "typewriter", etc.
    /// Exit animation at the end of the layer (fade_out, slide_*_out, zoom_out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<ExitPlan>,
    /// Kinetic typography for text layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_animation: Option<TextAnimationPlan>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExitPlan {
    pub effect: String,
    #[serde(default)]
    pub duration_sec: Option<f32>,
    #[serde(default)]
    pub easing: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextAnimationPlan {
    pub mode: String,   // words | chars | lines
    pub effect: String, // rise | fade | pop | type
    #[serde(default)]
    pub stagger_sec: Option<f32>,
    #[serde(default)]
    pub duration_sec: Option<f32>,
    #[serde(default)]
    pub easing: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationTrack {
    pub property: String, // "opacity", "transform.x", "transform.y", "transform.scale", "transform.rotation", "color", etc.
    pub keyframes: Vec<Keyframe>,
    pub easing: String, // "linear", "ease_in_out", "spring", "bounce", "cubic_bezier(0.25,0.1,0.25,1)"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f32, // 0.0 - 1.0 (relative to layer duration)
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionPlan {
    #[serde(rename = "type")]
    pub type_: String, // "wipe", "fade", "zoom", "slide", "none"
    pub duration_sec: f32,
    pub easing: String,
    pub direction: Option<String>, // for wipe/slide: "left", "right", "up", "down"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioPlan {
    pub tracks: Vec<AudioTrackPlan>,
    pub master_volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTrackPlan {
    pub id: String,
    pub name: String,
    #[serde(default = "default_audio_track_kind")]
    pub kind: String,
    pub asset_path: String,
    pub start_time: f32,
    pub duration_sec: Option<f32>, // None = full asset duration
    pub volume: f32,
    pub fade_in_sec: f32,
    pub fade_out_sec: f32,
    pub loop_audio: bool,
}

fn default_audio_track_kind() -> String {
    "music".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanMetadata {
    pub created_at: String,
    pub generator: String, // "nvidia_llm" | "local_fallback"
    pub skills_used: Vec<String>,
    pub references_used: Vec<String>,
    pub version: String,
}

/// Motion Director - The AI Creative Director for Motion Design
pub struct MotionDirector {
    skill_manager: SkillManager,
}

impl MotionDirector {
    pub fn new() -> Self {
        Self {
            skill_manager: SkillManager::new(),
        }
    }

    /// Generate a complete motion design plan from a briefing, then audit it against the
    /// briefing: on-screen commercial claims the user never gave are listed in
    /// `brief_fidelity.unverified_claims` (the UI blocks composition until they are resolved).
    pub async fn generate_plan(
        &self,
        app_data_dir: &Path,
        briefing: &MotionBriefing,
    ) -> AppResult<MotionDirectorPlan> {
        let mut plan = self.generate_plan_unaudited(app_data_dir, briefing).await?;
        let briefing_text = format!(
            "{} {} {} {}",
            briefing.prompt,
            briefing.title.clone().unwrap_or_default(),
            briefing.brand_identity.clone().unwrap_or_default(),
            briefing.audience.clone().unwrap_or_default()
        );
        plan.brief_fidelity.unverified_claims =
            crate::engines::motion_fidelity::audit_claims(&plan, &briefing_text);
        if plan.metadata.generator != "local_fallback" {
            if let Some(g) = crate::engines::motion_skills::director_guidance() {
                plan.metadata.skills_used.push(g.id());
            }
        }
        Ok(plan)
    }

    async fn generate_plan_unaudited(
        &self,
        app_data_dir: &Path,
        briefing: &MotionBriefing,
    ) -> AppResult<MotionDirectorPlan> {
        // Get enabled skills
        let skills = self.skill_manager.list_skills(None, None);
        let enabled_skills: Vec<&CreativeSkill> = skills.iter().filter(|s| s.enabled).collect();

        // Agente local escolhido explicitamente: sem fallback silencioso (erros são mostrados).
        if let Some(agent_id) = briefing
            .agent_id
            .as_deref()
            .filter(|a| !a.is_empty() && *a != "nvidia")
        {
            return self
                .generate_with_agent(agent_id, briefing, &enabled_skills)
                .await;
        }

        // Try NVIDIA LLM first
        let key_opt = SecureVault::get_secret(app_data_dir, NVIDIA_KEY_SECRET_NAME)?;
        if let Some(key) = key_opt {
            let trimmed_key = key.trim();
            if !trimmed_key.is_empty() {
                match self
                    .generate_with_llm(app_data_dir, briefing, &enabled_skills, trimmed_key)
                    .await
                {
                    Ok(plan) => return Ok(plan),
                    Err(e) => {
                        eprintln!(
                            "[MotionDirector] LLM generation failed: {}, using local fallback",
                            e
                        );
                    }
                }
            }
        }

        // Fallback to local generator
        self.generate_local_plan(briefing, &enabled_skills)
    }

    fn build_system_prompt(briefing: &MotionBriefing, skills: &[&CreativeSkill]) -> String {
        let skills_summary: String = skills
            .iter()
            .map(|s| format!("- **{}**: {}", s.name, s.description))
            .collect::<Vec<_>>()
            .join("\n");

        let references_summary = if briefing.references.is_empty() {
            "Nenhuma referência anexada.".to_string()
        } else {
            briefing
                .references
                .iter()
                .map(|r| format!("- {} ({}): {}", r.file_name, r.file_type, r.purpose))
                .collect::<Vec<_>>()
                .join("\n")
        };

        format!(
            r#"You are the Motion Director for ToolsOnDesk Creative Studio.
Your job is to create a complete, structured motion design plan from a user briefing.

OUTPUT FORMAT: You MUST return ONLY valid JSON matching this exact schema:
{{
  "project": {{
    "title": "string",
    "concept": "string",
    "style": "string",
    "width": number,
    "height": number,
    "fps": number,
    "duration_sec": number,
    "background_color": "string (hex)",
    "color_palette": ["string (hex)", ...],
    "typography": {{
      "primary_font": "string",
      "secondary_font": "string",
      "heading_size": number,
      "body_size": number,
      "accent_color": "string (hex)"
    }}
  }},
  "scenes": [
    {{
      "id": "string",
      "order": number,
      "title": "string",
      "duration_sec": number,
      "start_time": number,
      "description": "string",
      "visual_cue": "string",
      "narration": "string|null (spoken voice-over; keep distinct from on-screen text)",
      "camera_movement": "string|null",
      "layers": [
        {{
          "id": "string",
          "layer_type": "text|image|video|shape|gradient|svg|icon|screenshot|chart|group|audio",
          "name": "string",
          "content": "string",
          "asset_id": "string|null",
          "component_type": "MOTION Core component id|null",
          "component_data": "component-specific JSON object|null",
          "start_time": number,
          "duration_sec": number,
          "transform": {{
            "x": number, "y": number, "width": number, "height": number,
            "rotation": number, "scale": number, "opacity": number,
            "anchor_x": number, "anchor_y": number
          }},
          "style": {{
            "color": "string (hex)",
            "background_color": "string (hex)|null",
            "font_size": number|null,
            "font_family": "string|null",
            "font_weight": "string|null",
            "text_align": "string|null",
            "line_height": number|null,
            "letter_spacing": number|null,
            "border_radius": number|null,
            "border_width": number|null,
            "border_color": "string (hex)|null",
            "shadow": {{"offset_x": number, "offset_y": number, "blur": number, "color": "string (hex)"}}|null,
            "gradient": {{"type": "linear|radial", "stops": [{{"color": "string (hex)", "position": number}}, ...], "angle": number}}|null
          }},
          "animation": {{
            "tracks": [
              {{"property": "string", "keyframes": [{{"time": number, "value": number|string}}, ...], "easing": "string"}}, ...
            ],
            "preset": "string|null",
            "exit": {{"effect": "fade_out|slide_up_out|slide_down_out|slide_left_out|slide_right_out|zoom_out", "duration_sec": number, "easing": "string"}}|null,
            "text_animation": {{"mode": "words|chars|lines", "effect": "rise|fade|pop|type", "stagger_sec": number, "duration_sec": number, "easing": "string"}}|null
          }}|null,
          "z_index": number
        }}, ...
      ],
      "transition_in": {{"type": "string", "duration_sec": number, "easing": "string", "direction": "string|null"}}|null,
      "transition_out": {{"type": "string", "duration_sec": number, "easing": "string", "direction": "string|null"}}|null
    }}, ...
  ],
  "audio": {{
    "tracks": [
      {{"id": "string", "name": "string", "kind": "narration|music|sfx", "asset_path": "string", "start_time": number, "duration_sec": number|null, "volume": number, "fade_in_sec": number, "fade_out_sec": number, "loop_audio": boolean}}, ...
    ],
    "master_volume": number
  }}|null,
  "metadata": {{
    "created_at": "ISO8601",
    "generator": "nvidia_llm",
    "skills_used": ["string", ...],
    "references_used": ["string", ...],
    "version": "1.0"
  }},
  "brief_fidelity": {{
    "facts_used": ["exact facts copied from the briefing", ...],
    "suggestions": ["creative proposals that the user did NOT provide", ...],
    "open_questions": ["information you need from the user", ...],
    "asset_requests": ["image/audio you would use if the user approves one", ...]
  }}
}}

FIDELITY TO THE BRIEFING (mandatory):
- On-screen text may only state facts present in the BRIEFING below. NEVER invent prices, discounts,
  percentages, free shipping, products, product names, benefits, guarantees, statistics, dates or
  testimonials. If the briefing does not give an offer, do not create one.
- When information is missing, use neutral copy (brand name, the user's own words, a generic call to
  action without promises) and list what is missing in brief_fidelity.open_questions.
- Keep spoken narration, on-screen text, visual directions, music, and sound effects as separate
  fields. For an explainer, write a complete spoken explanation, not a list of headings; narration
  must remain reviewable per scene and must not add unsupported facts.
- Every creative choice that is not in the briefing (palette, slogan, tone) goes to
  brief_fidelity.suggestions. Copy each briefing fact you used into brief_fidelity.facts_used.

ASSETS (mandatory):
- asset_id may only be one of the APPROVED ASSETS ids listed below. Never invent ids or paths.
- If a scene would need a picture that is not approved, do not create an image layer: describe it in
  brief_fidelity.asset_requests and use typography/shapes/icons instead.
- audio.tracks[].asset_path must be the id of an APPROVED audio asset, otherwise "audio": null.

RENDERABLE MOTION VOCABULARY (only these are rendered; anything else is reported as unsupported):
- animation.preset (entrance): fade_in, slide_up, slide_down, slide_left, slide_right, zoom_in,
  scale_in, bounce, spring, wipe, pulse, typewriter.
- animation.tracks[].property: x, y, scale, rotation, opacity (numeric keyframes, ≥2 per track;
  x/y are absolute 0..1 canvas positions, scale absolute, rotation degrees, opacity 0..1).
- animation.exit.effect: fade_out, slide_up_out, slide_down_out, slide_left_out, slide_right_out, zoom_out.
- animation.text_animation (text layers): mode words|chars|lines, effect rise|fade|pop|type.
- easing: linear, ease_in, ease_out, ease_in_out, spring, bounce.
- scene transition_in/out.type: fade, zoom, slide (direction left|right|up|down), wipe (direction).
- scene camera_movement: push_in, pull_out, pan_left, pan_right, tilt_up, tilt_down, drift, ken_burns, or null.
- layer_type "svg" (vector decoration): set content to "" and component_data to
  {{"svg_generator": {{"kind": "perspective_grid|line_grid|dot_grid|particle_field|orbit_rings", "color": "hex color, e.g. 00D1FF prefixed by a hash sign"}}}}
  (optional numeric params: lines, rows, cols, horizon 0..0.9, stroke_width, radius, count, seed, rings, tilt).
  Only if you need a custom shape, content may be ONE complete SVG document <svg xmlns='http://www.w3.org/2000/svg' viewBox='…'>…</svg>
  with no markdown fences, no prose, no data: URI, no <script>, no on* handlers, no external href.
  NEVER put a description of the picture in content.
Use them deliberately: kinetic typography for the key message, staggered entrances, a camera move
per scene, transitions between scenes, exits before the next beat. Avoid static cards.

CONSTRAINTS:
1. ALL numeric values must be valid numbers (not strings)
2. ALL colors must be hex strings (e.g., "15F5BA" with leading #)
3. Transform values (x,y,width,height) are 0.0-1.0 relative. x,y are the TOP-LEFT corner of the
   layer box, NOT its centre (a full-frame background is x=0,y=0,width=1,height=1; a centred box of
   width 0.8 has x=0.1). anchor_x/anchor_y only set the pivot for rotation/scale.
   SAFE AREA: keep every text/icon box inside [0.06, 0.94] horizontally and vertically; text wraps
   inside its box width, so give titles a wide box (≈0.88) and a font size that fits.
   Shapes: put the geometry in component_data.shape (rectangle, rounded_rectangle, circle, ellipse,
   ring, pill, line); shape content is NOT displayed — use a text layer for words.
4. Layer start_time and duration_sec are in seconds
5. Animation keyframe time is 0.0-1.0 relative to layer duration
6. Use the brand typography/colors given in the briefing. If none is given, propose a palette and
   list it in brief_fidelity.suggestions (do not present it as the client's brand).
7. Scenes must not overlap: scene start_time = previous start_time + duration_sec
8. Each layer's start_time + duration_sec must fit inside its scene
9. Vary composition, scale and focal point from scene to scene (no repeated title-card layout)
10. Create MULTIPLE scenes (minimum 3, maximum 8)
11. Each scene must have 2+ layers with different types
12. Use skills knowledge for creative decisions
13. Incorporate APPROVED assets as real layers; never reference unapproved files
14. NO markdown, NO explanation - ONLY the JSON object

BRIEFING:
- User Prompt: {prompt}
- Project Type: {project_type}
- Style: {style}
- Target Duration: {duration_sec}s
- Aspect Ratio: {aspect_ratio}
- Platform: {platform}
- Target Audience: {audience}
- Brand Identity: {brand}

SKILLS AVAILABLE:
{skills_summary}

REFERENCES:
{references_summary}

APPROVED ASSETS (the only valid asset_id values):
{approved_summary}
{skill_guidance}
Generate a professional motion design plan now."#,
            prompt = briefing.prompt,
            project_type = briefing.project_type,
            style = briefing.style,
            duration_sec = briefing.duration_sec.unwrap_or(15.0),
            aspect_ratio = briefing.aspect_ratio,
            platform = briefing.platform.clone().unwrap_or_default(),
            audience = briefing.audience.clone().unwrap_or_default(),
            brand = briefing.brand_identity.clone().unwrap_or_default(),
            skills_summary = skills_summary,
            references_summary = references_summary,
            approved_summary = if briefing.approved_assets.is_empty() {
                "(none — do not create image/screenshot/video layers or audio)".to_string()
            } else {
                briefing
                    .approved_assets
                    .iter()
                    .map(|a| format!("- id \"{}\" · {} · {}", a.id, a.kind, a.name))
                    .collect::<Vec<_>>()
                    .join("\n")
            },
            skill_guidance = crate::engines::motion_skills::director_guidance()
                .map(|g| g.prompt_block())
                .unwrap_or_default(),
        )
    }

    async fn generate_with_agent(
        &self,
        agent_id: &str,
        briefing: &MotionBriefing,
        skills: &[&CreativeSkill],
    ) -> AppResult<MotionDirectorPlan> {
        let system_prompt = Self::build_system_prompt(briefing, skills).replace(
            "\"generator\": \"nvidia_llm\"",
            &format!("\"generator\": \"agent:{agent_id}\""),
        );
        let req = crate::engines::agents::RunRequest {
            prompt: "Generate the motion design plan as JSON only.".into(),
            model: briefing.agent_model.clone(),
            system_instruction: Some(system_prompt),
            images: vec![],
            timeout: crate::engines::agents::runner::clamp_timeout(Some(300)),
        };
        let text = crate::engines::AgentManager::execute(
            agent_id,
            req,
            briefing.agent_run_id.as_deref(),
            &|_| {},
        )
        .await?;
        let mut plan = Self::parse_agent_plan(&text)?;
        plan.metadata.generator = format!("agent:{agent_id}");
        Ok(plan)
    }

    /// Extrai o objeto JSON da resposta (aceita cercas ```json e texto ao redor) e valida o plano.
    pub fn parse_agent_plan(text: &str) -> AppResult<MotionDirectorPlan> {
        let start = text.find('{');
        let end = text.rfind('}');
        let (Some(s), Some(e)) = (start, end) else {
            return Err(AppError::Creative(
                "O agente não retornou um objeto JSON de plano.".into(),
            ));
        };
        if e <= s {
            return Err(AppError::Creative(
                "Resposta do agente sem JSON válido.".into(),
            ));
        }
        let plan: MotionDirectorPlan = serde_json::from_str(&text[s..=e]).map_err(|err| {
            AppError::Creative(format!(
                "JSON do agente não corresponde ao esquema do plano: {err}"
            ))
        })?;
        if plan.scenes.is_empty() {
            return Err(AppError::Creative(
                "O plano do agente não contém cenas.".into(),
            ));
        }
        Ok(plan)
    }

    async fn generate_with_llm(
        &self,
        _app_data_dir: &Path,
        briefing: &MotionBriefing,
        skills: &[&CreativeSkill],
        api_key: &str,
    ) -> AppResult<MotionDirectorPlan> {
        let system_prompt = Self::build_system_prompt(briefing, skills);

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| AppError::Internal(format!("HTTP client error: {}", e)))?;

        let candidate_models = [
            "nvidia/llama-3.1-nemotron-70b-instruct",
            "nvidia/nemotron-4-340b-instruct",
            "mistralai/mistral-large-2-instruct",
            "meta/llama-3.2-90b-vision-instruct",
        ];

        let endpoint = format!("{}/chat/completions", NVIDIA_CHAT_BASE_URL);

        for model_id in candidate_models {
            let payload = serde_json::json!({
                "model": model_id,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": "Generate the motion design plan as JSON only."}
                ],
                "temperature": 0.3,
                "max_tokens": 4000,
                "response_format": {"type": "json_object"},
            });

            let resp = client
                .post(&endpoint)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", api_key),
                )
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .json(&payload)
                .send()
                .await;

            match resp {
                Ok(r) => {
                    let status = r.status();
                    if status.is_success() {
                        let body: serde_json::Value = r.json().await.map_err(|e| {
                            AppError::Nvidia(format!("Invalid JSON response: {}", e))
                        })?;

                        if let Some(content) = body
                            .get("choices")
                            .and_then(|c| c.get(0))
                            .and_then(|c| c.get("message"))
                            .and_then(|m| m.get("content"))
                            .and_then(|v| v.as_str())
                        {
                            if let Ok(plan) = serde_json::from_str::<MotionDirectorPlan>(content) {
                                return Ok(plan);
                            } else {
                                eprintln!("[MotionDirector] Failed to parse LLM JSON response");
                            }
                        }
                    } else if status.as_u16() == 410 || status.as_u16() == 404 {
                        continue;
                    } else if status.as_u16() == 401 {
                        return Err(AppError::Nvidia("Invalid NVIDIA API key".into()));
                    }
                }
                Err(e) => {
                    eprintln!("[MotionDirector] Connection error with {}: {}", model_id, e);
                }
            }
        }

        Err(AppError::Nvidia("All LLM models unavailable".into()))
    }

    fn parse_aspect_ratio(ratio: &str, width: Option<u32>, height: Option<u32>) -> (u32, u32) {
        if let (Some(w), Some(h)) = (width, height) {
            return (w, h);
        }
        match ratio {
            "16:9" => (1920, 1080),
            "9:16" => (1080, 1920),
            "1:1" => (1080, 1080),
            "4:3" => (1440, 1080),
            "3:4" => (1080, 1440),
            "21:9" => (2560, 1080),
            _ => (1080, 1920), // Default to vertical
        }
    }

    fn generate_local_plan(
        &self,
        briefing: &MotionBriefing,
        skills: &[&CreativeSkill],
    ) -> AppResult<MotionDirectorPlan> {
        let (width, height) =
            Self::parse_aspect_ratio(&briefing.aspect_ratio, briefing.width, briefing.height);
        let duration = briefing.duration_sec.unwrap_or(15.0);
        let fps = briefing.fps.unwrap_or(30);
        let now = chrono::Utc::now().to_rfc3339();

        // Create a structured multi-scene plan based on briefing and skills
        let scenes = self.build_scenes_from_briefing(briefing, width, height, duration, skills);
        let total_duration: f32 = scenes.iter().map(|s| s.duration_sec).sum();

        let project = MotionProjectPlan {
            title: briefing
                .title
                .clone()
                .unwrap_or_else(|| "Motion Project".to_string()),
            concept: briefing.prompt.clone(),
            style: briefing.style.clone(),
            width,
            height,
            fps,
            duration_sec: total_duration,
            background_color: "#0B0F10".to_string(),
            color_palette: vec![
                "#0B0F10".to_string(),
                "#141A1C".to_string(),
                "#15F5BA".to_string(),
                "#F3F4F6".to_string(),
            ],
            typography: TypographyPlan {
                primary_font: "Geist".to_string(),
                secondary_font: "Geist Mono".to_string(),
                heading_size: 72.0,
                body_size: 24.0,
                accent_color: "#15F5BA".to_string(),
            },
        };

        Ok(MotionDirectorPlan {
            project,
            scenes,
            audio: None,
            brief_fidelity: BriefFidelity {
                facts_used: vec![briefing.prompt.clone()],
                suggestions: vec![
                    "Plano local (sem IA): estrutura de cenas, paleta e movimentos são sugestões genéricas.".into(),
                ],
                open_questions: vec![],
                asset_requests: vec![],
                unverified_claims: vec![],
            },
            metadata: PlanMetadata {
                created_at: now,
                generator: "local_fallback".to_string(),
                skills_used: skills.iter().map(|s| s.name.clone()).collect(),
                references_used: briefing
                    .references
                    .iter()
                    .map(|r| r.file_path.clone())
                    .collect(),
                version: "1.0".to_string(),
            },
        })
    }

    fn build_scenes_from_briefing(
        &self,
        briefing: &MotionBriefing,
        width: u32,
        height: u32,
        duration: f32,
        skills: &[&CreativeSkill],
    ) -> Vec<ScenePlan> {
        let mut scenes = Vec::new();
        let mut current_time = 0.0;

        // Determine scene structure based on project type and duration
        let scene_configs = self.determine_scene_structure(briefing, duration, skills);

        for (idx, config) in scene_configs.iter().enumerate() {
            let scene_duration = config.duration;
            let layers = self.build_layers_for_scene(briefing, config, width, height, idx, skills);

            let scene = ScenePlan {
                id: format!("scene-{}", idx + 1),
                order: (idx + 1) as u32,
                title: config.title.clone(),
                duration_sec: scene_duration,
                start_time: current_time,
                description: config.description.clone(),
                visual_cue: config.visual_cue.clone(),
                narration: None,
                camera_movement: config.camera_movement.clone(),
                layers,
                transition_in: if idx == 0 {
                    None
                } else {
                    Some(TransitionPlan {
                        type_: "fade".to_string(),
                        duration_sec: 0.5,
                        easing: "ease_in_out".to_string(),
                        direction: None,
                    })
                },
                transition_out: if idx == scene_configs.len() - 1 {
                    None
                } else {
                    Some(TransitionPlan {
                        type_: "wipe".to_string(),
                        duration_sec: 0.6,
                        easing: "ease_in_out".to_string(),
                        direction: Some("left".to_string()),
                    })
                },
            };

            current_time += scene_duration;
            scenes.push(scene);
        }

        scenes
    }

    fn determine_scene_structure(
        &self,
        briefing: &MotionBriefing,
        duration: f32,
        skills: &[&CreativeSkill],
    ) -> Vec<SceneConfig> {
        let _has_storyboard_skill = skills.iter().any(|s| s.name == "storyboard-creation");
        let _has_shortform_skill = skills.iter().any(|s| s.name == "short-form-storytelling");
        let _has_advertising_skill = skills.iter().any(|s| s.name == "advertising-design");
        let _has_brand_skill = skills.iter().any(|s| s.name == "brand-identity");
        let _has_logo_anim_skill = skills.iter().any(|s| s.name == "logo-animation");
        let _has_kinetic_type_skill = skills.iter().any(|s| s.name == "kinetic-typography");
        let _has_transitions_skill = skills.iter().any(|s| s.name == "motion-transitions");
        let has_camera_skill = skills.iter().any(|s| s.name == "camera-animation");
        let has_3d_skill = skills.iter().any(|s| s.name == "procedural-3d-scenes");

        let num_scenes = if duration <= 8.0 {
            3
        } else if duration <= 20.0 {
            4
        } else {
            5
        };
        let scene_duration = duration / num_scenes as f32;

        match briefing.project_type.as_str() {
            "advertising" | "promo" | "commercial" => {
                vec![
                    SceneConfig {
                        title: "Hook / Gancho".to_string(),
                        duration: scene_duration.min(3.0),
                        description: "Abertura impactante com gancho visual e textual".to_string(),
                        visual_cue:
                            "Entrada cinética do título principal com partículas ou brilho mint"
                                .to_string(),
                        camera_movement: if has_camera_skill {
                            Some("push_in".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "Produto / Valor".to_string(),
                        duration: scene_duration * 1.5,
                        description: "Apresentação do produto/serviço com benefícios visuais"
                            .to_string(),
                        visual_cue:
                            "Screenshot real da aplicação com zoom e pan simulado (Ken Burns)"
                                .to_string(),
                        camera_movement: if has_camera_skill {
                            Some("ken_burns".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "Funcionalidades / Prova".to_string(),
                        duration: scene_duration * 1.2,
                        description: "Destaque de 3+ funcionalidades com animações independentes"
                            .to_string(),
                        visual_cue: "Cards animados em cascade/stagger com ícones e métricas"
                            .to_string(),
                        camera_movement: if has_3d_skill {
                            Some("drift".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "CTA / Encerramento".to_string(),
                        duration: scene_duration,
                        description: "Logotipo, chamada para ação e saída animada".to_string(),
                        visual_cue: "Logo com animação spring + brilho sweep + botão CTA pulsante"
                            .to_string(),
                        camera_movement: None,
                    },
                ]
            }
            "reels" | "shorts" | "tiktok" | "vertical" => {
                vec![
                    SceneConfig {
                        title: "Gancho (0-3s)".to_string(),
                        duration: 3.0,
                        description: "Pergunta instigante ou visual surpreendente".to_string(),
                        visual_cue: "Texto cinético palavra-por-palavra com máscara de revelação"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Entrega de Valor (3-10s)".to_string(),
                        duration: 7.0,
                        description: "Demonstração rápida do produto em ação".to_string(),
                        visual_cue: "Screen recording ou mockup animado com setas indicativas"
                            .to_string(),
                        camera_movement: if has_camera_skill {
                            Some("pan_left".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "CTA Final (10-15s)".to_string(),
                        duration: 5.0,
                        description: "Oferta + seta para botão de ação".to_string(),
                        visual_cue: "Botão animado com pulse + texto 'Baixe Agora'".to_string(),
                        camera_movement: None,
                    },
                ]
            }
            "brand" | "logo" | "identity" => {
                vec![
                    SceneConfig {
                        title: "Abertura Atmosférica".to_string(),
                        duration: scene_duration,
                        description: "Construção do ambiente da marca".to_string(),
                        visual_cue: "Gradiente animado + partículas sutis + silhueta do logo"
                            .to_string(),
                        camera_movement: if has_camera_skill {
                            Some("push_in".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "Revelação do Logo".to_string(),
                        duration: scene_duration,
                        description: "Animação principal da marca".to_string(),
                        visual_cue: "Logo com escala elástica (spring) + sweep de luz mint 45°"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Tagline & Identidade".to_string(),
                        duration: scene_duration,
                        description: "Slogan e elementos de identidade visual".to_string(),
                        visual_cue: "Tipografia cinética escalonada + paleta de cores da marca"
                            .to_string(),
                        camera_movement: None,
                    },
                ]
            }
            "explainer" | "educational" | "demo" => {
                vec![
                    SceneConfig {
                        title: "Problema / Contexto".to_string(),
                        duration: scene_duration,
                        description: "Apresentação do problema que resolve".to_string(),
                        visual_cue: "Ilustração ou screenshot do 'antes' com destaque na dor"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Solução / Demonstração".to_string(),
                        duration: scene_duration * 1.5,
                        description: "Walkthrough da solução passo a passo".to_string(),
                        visual_cue: "Interface real animada com callouts e setas".to_string(),
                        camera_movement: if has_camera_skill {
                            Some("pan_right".to_string())
                        } else {
                            None
                        },
                    },
                    SceneConfig {
                        title: "Benefícios / Resultados".to_string(),
                        duration: scene_duration,
                        description: "Métricas e transformação (antes vs depois)".to_string(),
                        visual_cue: "Contadores animados + gráfico comparativo + depoimento visual"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Próximos Passos".to_string(),
                        duration: scene_duration,
                        description: "CTA claro para próxima ação".to_string(),
                        visual_cue: "Botão CTA + QR code ou link curto + logo".to_string(),
                        camera_movement: None,
                    },
                ]
            }
            _ => {
                // Generic fallback
                vec![
                    SceneConfig {
                        title: "Introdução".to_string(),
                        duration: scene_duration,
                        description: "Abertura com título principal".to_string(),
                        visual_cue: "Título animado com entrada slide-up + fundo gradiente"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Desenvolvimento".to_string(),
                        duration: scene_duration * 1.5,
                        description: "Conteúdo principal em múltiplas camadas".to_string(),
                        visual_cue: "Elementos visuais (imagens/ícones) + textos de apoio animados"
                            .to_string(),
                        camera_movement: None,
                    },
                    SceneConfig {
                        title: "Conclusão".to_string(),
                        duration: scene_duration,
                        description: "Fechamento com CTA".to_string(),
                        visual_cue: "Logo + chamada para ação + saída fade".to_string(),
                        camera_movement: None,
                    },
                ]
            }
        }
    }

    fn build_layers_for_scene(
        &self,
        briefing: &MotionBriefing,
        config: &SceneConfig,
        _width: u32,
        _height: u32,
        scene_idx: usize,
        skills: &[&CreativeSkill],
    ) -> Vec<LayerPlan> {
        let mut layers = Vec::new();
        let has_kinetic_type = skills.iter().any(|s| s.name == "kinetic-typography");
        let has_logo_anim = skills.iter().any(|s| s.name == "logo-animation");
        let has_brand = skills.iter().any(|s| s.name == "brand-identity");
        let _has_3d = skills.iter().any(|s| s.name == "procedural-3d-scenes");
        let has_advertising = skills.iter().any(|s| s.name == "advertising-design");

        // Background layer (always first)
        layers.push(LayerPlan {
            id: format!("bg-{}", scene_idx),
            layer_type: LayerType::Gradient,
            name: "Background".to_string(),
            content: "".to_string(),
            asset_id: None,
            start_time: 0.0,
            duration_sec: config.duration,
            transform: TransformPlan {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
                rotation: 0.0,
                scale: 1.0,
                opacity: 1.0,
                anchor_x: 0.0,
                anchor_y: 0.0,
            },
            style: StylePlan {
                color: "transparent".to_string(),
                background_color: None,
                font_size: None,
                font_family: None,
                font_weight: None,
                text_align: None,
                line_height: None,
                letter_spacing: None,
                border_radius: None,
                border_width: None,
                border_color: None,
                shadow: None,
                gradient: Some(GradientPlan {
                    type_: "linear".to_string(),
                    stops: vec![
                        GradientStopPlan {
                            color: "#0B0F10".to_string(),
                            position: 0.0,
                        },
                        GradientStopPlan {
                            color: "#141A1C".to_string(),
                            position: 1.0,
                        },
                    ],
                    angle: 135.0,
                }),
            },
            animation: None,
            z_index: -100,
            component_type: None,
            component_data: None,
        });

        // Reference images as layers
        for (ref_idx, reference) in briefing.references.iter().enumerate() {
            if matches!(reference.file_type.as_str(), "image" | "screenshot") {
                let layer_start = (ref_idx as f32 * 0.3).min(config.duration * 0.5);
                layers.push(LayerPlan {
                    id: format!("ref-{}-{}", scene_idx, ref_idx),
                    layer_type: LayerType::Image,
                    name: reference.file_name.clone(),
                    content: reference.file_path.clone(),
                    asset_id: Some(reference.id.clone()),
                    start_time: layer_start,
                    duration_sec: config.duration - layer_start,
                    transform: TransformPlan {
                        x: 0.1,
                        y: 0.15,
                        width: 0.8,
                        height: 0.6,
                        rotation: 0.0,
                        scale: 1.0,
                        opacity: 1.0,
                        anchor_x: 0.5,
                        anchor_y: 0.5,
                    },
                    style: StylePlan {
                        color: "#FFFFFF".to_string(),
                        background_color: None,
                        font_size: None,
                        font_family: None,
                        font_weight: None,
                        text_align: None,
                        line_height: None,
                        letter_spacing: None,
                        border_radius: Some(12.0),
                        border_width: Some(2.0),
                        border_color: Some("#15F5BA".to_string()),
                        shadow: Some(ShadowPlan {
                            offset_x: 0.0,
                            offset_y: 20.0,
                            blur: 40.0,
                            color: "#000000".to_string(),
                        }),
                        gradient: None,
                    },
                    animation: Some(AnimationPlan {
                        tracks: vec![
                            AnimationTrack {
                                property: "transform.scale".to_string(),
                                keyframes: vec![
                                    Keyframe {
                                        time: 0.0,
                                        value: serde_json::json!(0.85),
                                    },
                                    Keyframe {
                                        time: 0.5,
                                        value: serde_json::json!(1.0),
                                    },
                                    Keyframe {
                                        time: 1.0,
                                        value: serde_json::json!(1.02),
                                    },
                                ],
                                easing: "ease_in_out".to_string(),
                            },
                            AnimationTrack {
                                property: "opacity".to_string(),
                                keyframes: vec![
                                    Keyframe {
                                        time: 0.0,
                                        value: serde_json::json!(0.0),
                                    },
                                    Keyframe {
                                        time: 0.3,
                                        value: serde_json::json!(1.0),
                                    },
                                ],
                                easing: "ease_in_out".to_string(),
                            },
                        ],
                        preset: Some("zoom_in".to_string()),
                        exit: None,
                        text_animation: None,
                    }),
                    z_index: 10 + ref_idx as i32,
                    component_type: None,
                    component_data: None,
                });
            }
        }

        // Text layers based on scene type
        let headline = self.extract_headline(&briefing.prompt, scene_idx);

        if scene_idx == 0 {
            // Hook scene - main headline with kinetic typography
            layers.push(self.create_text_layer(
                &format!("headline-{}", scene_idx),
                "Título Principal",
                &headline,
                0.2,
                config.duration - 0.2,
                TransformPlan {
                    x: 0.08,
                    y: 0.25,
                    width: 0.84,
                    height: 0.18,
                    rotation: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    anchor_x: 0.0,
                    anchor_y: 0.0,
                },
                StylePlan {
                    color: "#15F5BA".to_string(),
                    background_color: None,
                    font_size: Some(72.0),
                    font_family: Some("Geist".to_string()),
                    font_weight: Some("700".to_string()),
                    text_align: Some("left".to_string()),
                    line_height: Some(1.1),
                    letter_spacing: Some(-0.02),
                    border_radius: None,
                    border_width: None,
                    border_color: None,
                    shadow: Some(ShadowPlan {
                        offset_x: 0.0,
                        offset_y: 4.0,
                        blur: 20.0,
                        color: "#000000".to_string(),
                    }),
                    gradient: None,
                },
                has_kinetic_type,
            ));
        } else if scene_idx == config.duration as usize - 1
            || config.title.contains("CTA")
            || config.title.contains("Encerramento")
        {
            // CTA scene - logo + button
            layers.push(self.create_text_layer(
                &format!("cta-{}", scene_idx),
                "Call to Action",
                "Saiba mais",
                0.5,
                config.duration - 0.5,
                TransformPlan {
                    x: 0.2,
                    y: 0.7,
                    width: 0.6,
                    height: 0.12,
                    rotation: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                StylePlan {
                    color: "#0B0F10".to_string(),
                    background_color: Some("#15F5BA".to_string()),
                    font_size: Some(36.0),
                    font_family: Some("Geist".to_string()),
                    font_weight: Some("700".to_string()),
                    text_align: Some("center".to_string()),
                    line_height: Some(1.0),
                    letter_spacing: Some(0.05),
                    border_radius: Some(50.0),
                    border_width: None,
                    border_color: None,
                    shadow: Some(ShadowPlan {
                        offset_x: 0.0,
                        offset_y: 8.0,
                        blur: 24.0,
                        color: "#15F5BA".to_string(),
                    }),
                    gradient: None,
                },
                true,
            ));

            // Brand text only when the user named the brand (title); the app name is never used.
            let brand_text = briefing.title.clone().filter(|t| !t.trim().is_empty());
            if let (true, Some(brand_text)) = (has_logo_anim || has_brand, brand_text) {
                layers.push(LayerPlan {
                    id: format!("logo-{}", scene_idx),
                    layer_type: LayerType::Text,
                    name: "Marca".to_string(),
                    content: brand_text,
                    asset_id: None,
                    start_time: 0.3,
                    duration_sec: config.duration - 0.3,
                    transform: TransformPlan {
                        x: 0.35,
                        y: 0.3,
                        width: 0.3,
                        height: 0.3,
                        rotation: 0.0,
                        scale: 1.0,
                        opacity: 1.0,
                        anchor_x: 0.5,
                        anchor_y: 0.5,
                    },
                    style: StylePlan {
                        color: "#15F5BA".to_string(),
                        background_color: None,
                        font_size: None,
                        font_family: None,
                        font_weight: None,
                        text_align: None,
                        line_height: None,
                        letter_spacing: None,
                        border_radius: None,
                        border_width: None,
                        border_color: None,
                        shadow: Some(ShadowPlan {
                            offset_x: 0.0,
                            offset_y: 0.0,
                            blur: 30.0,
                            color: "#15F5BA".to_string(),
                        }),
                        gradient: None,
                    },
                    animation: Some(AnimationPlan {
                        tracks: vec![
                            AnimationTrack {
                                property: "transform.scale".to_string(),
                                keyframes: vec![
                                    Keyframe {
                                        time: 0.0,
                                        value: serde_json::json!(0.5),
                                    },
                                    Keyframe {
                                        time: 0.4,
                                        value: serde_json::json!(1.1),
                                    },
                                    Keyframe {
                                        time: 0.6,
                                        value: serde_json::json!(1.0),
                                    },
                                ],
                                easing: "spring".to_string(),
                            },
                            AnimationTrack {
                                property: "opacity".to_string(),
                                keyframes: vec![
                                    Keyframe {
                                        time: 0.0,
                                        value: serde_json::json!(0.0),
                                    },
                                    Keyframe {
                                        time: 0.2,
                                        value: serde_json::json!(1.0),
                                    },
                                ],
                                easing: "ease_in_out".to_string(),
                            },
                        ],
                        preset: Some("spring".to_string()),
                        exit: None,
                        text_animation: None,
                    }),
                    z_index: 50,
                    component_type: None,
                    component_data: None,
                });
            }
        } else {
            // Middle scenes - feature cards, benefits, etc.
            let features = self.extract_features(&briefing.prompt);
            for (feat_idx, feature) in features.iter().enumerate().take(3) {
                let delay = feat_idx as f32 * 0.15;
                layers.push(self.create_feature_card(
                    &format!("feat-{}-{}", scene_idx, feat_idx),
                    feature,
                    0.3 + delay,
                    config.duration - 0.3 - delay,
                    TransformPlan {
                        x: 0.08,
                        y: 0.2 + (feat_idx as f32 * 0.25),
                        width: 0.84,
                        height: 0.2,
                        rotation: 0.0,
                        scale: 1.0,
                        opacity: 1.0,
                        anchor_x: 0.0,
                        anchor_y: 0.0,
                    },
                    has_kinetic_type,
                ));
            }
        }

        // Add decorative shapes/elements
        if has_advertising && scene_idx > 0 {
            layers.push(LayerPlan {
                id: format!("accent-{}-1", scene_idx),
                layer_type: LayerType::Shape,
                name: "Accent Bar".to_string(),
                content: "".to_string(),
                asset_id: None,
                start_time: 0.1,
                duration_sec: config.duration - 0.1,
                transform: TransformPlan {
                    x: 0.08,
                    y: 0.15,
                    width: 0.12,
                    height: 0.006,
                    rotation: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    anchor_x: 0.0,
                    anchor_y: 0.0,
                },
                style: StylePlan {
                    color: "#15F5BA".to_string(),
                    background_color: None,
                    font_size: None,
                    font_family: None,
                    font_weight: None,
                    text_align: None,
                    line_height: None,
                    letter_spacing: None,
                    border_radius: Some(3.0),
                    border_width: None,
                    border_color: None,
                    shadow: None,
                    gradient: None,
                },
                animation: Some(AnimationPlan {
                    tracks: vec![AnimationTrack {
                        property: "transform.scale".to_string(),
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: serde_json::json!(0.0),
                            },
                            Keyframe {
                                time: 0.4,
                                value: serde_json::json!(1.0),
                            },
                        ],
                        easing: "spring".to_string(),
                    }],
                    preset: Some("scale_in".to_string()),
                    exit: None,
                    text_animation: None,
                }),
                z_index: 5,
                component_type: None,
                component_data: None,
            });
        }

        layers
    }

    fn create_text_layer(
        &self,
        id: &str,
        name: &str,
        content: &str,
        start_time: f32,
        duration: f32,
        transform: TransformPlan,
        style: StylePlan,
        kinetic: bool,
    ) -> LayerPlan {
        let animation = if kinetic {
            Some(AnimationPlan {
                tracks: vec![
                    AnimationTrack {
                        property: "transform.y".to_string(),
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: serde_json::json!(transform.y + 0.08),
                            },
                            Keyframe {
                                time: 0.5,
                                value: serde_json::json!(transform.y),
                            },
                        ],
                        easing: "spring".to_string(),
                    },
                    AnimationTrack {
                        property: "opacity".to_string(),
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: serde_json::json!(0.0),
                            },
                            Keyframe {
                                time: 0.3,
                                value: serde_json::json!(1.0),
                            },
                        ],
                        easing: "ease_in_out".to_string(),
                    },
                ],
                preset: Some("slide_up".to_string()),
                exit: Some(ExitPlan {
                    effect: "fade_out".into(),
                    duration_sec: Some(0.35),
                    easing: Some("ease_in".into()),
                }),
                text_animation: Some(TextAnimationPlan {
                    mode: "words".into(),
                    effect: "rise".into(),
                    stagger_sec: Some(0.08),
                    duration_sec: Some(0.5),
                    easing: Some("ease_out".into()),
                }),
            })
        } else {
            Some(AnimationPlan {
                tracks: vec![AnimationTrack {
                    property: "opacity".to_string(),
                    keyframes: vec![
                        Keyframe {
                            time: 0.0,
                            value: serde_json::json!(0.0),
                        },
                        Keyframe {
                            time: 0.4,
                            value: serde_json::json!(1.0),
                        },
                    ],
                    easing: "ease_in_out".to_string(),
                }],
                preset: Some("fade_in".to_string()),
                exit: None,
                text_animation: None,
            })
        };

        LayerPlan {
            id: id.to_string(),
            layer_type: LayerType::Text,
            name: name.to_string(),
            content: content.to_string(),
            asset_id: None,
            start_time,
            duration_sec: duration,
            transform,
            style,
            animation,
            z_index: 20,
            component_type: None,
            component_data: None,
        }
    }

    fn create_feature_card(
        &self,
        id: &str,
        content: &str,
        start_time: f32,
        duration: f32,
        transform: TransformPlan,
        kinetic: bool,
    ) -> LayerPlan {
        let start_x = transform.x; // Extract before move
        LayerPlan {
            id: id.to_string(),
            layer_type: LayerType::Shape,
            name: "Feature Card".to_string(),
            content: content.to_string(),
            asset_id: None,
            start_time,
            duration_sec: duration,
            transform,
            style: StylePlan {
                color: "#F3F4F6".to_string(),
                background_color: Some("#141A1C".to_string()),
                font_size: Some(28.0),
                font_family: Some("Geist".to_string()),
                font_weight: Some("500".to_string()),
                text_align: Some("left".to_string()),
                line_height: Some(1.3),
                letter_spacing: None,
                border_radius: Some(12.0),
                border_width: Some(1.0),
                border_color: Some("#1F292B".to_string()),
                shadow: Some(ShadowPlan {
                    offset_x: 0.0,
                    offset_y: 8.0,
                    blur: 24.0,
                    color: "#000000".to_string(),
                }),
                gradient: None,
            },
            animation: if kinetic {
                Some(AnimationPlan {
                    tracks: vec![
                        AnimationTrack {
                            property: "transform.x".to_string(),
                            keyframes: vec![
                                Keyframe {
                                    time: 0.0,
                                    value: serde_json::json!(start_x - 0.1),
                                },
                                Keyframe {
                                    time: 0.5,
                                    value: serde_json::json!(start_x),
                                },
                            ],
                            easing: "spring".to_string(),
                        },
                        AnimationTrack {
                            property: "opacity".to_string(),
                            keyframes: vec![
                                Keyframe {
                                    time: 0.0,
                                    value: serde_json::json!(0.0),
                                },
                                Keyframe {
                                    time: 0.3,
                                    value: serde_json::json!(1.0),
                                },
                            ],
                            easing: "ease_in_out".to_string(),
                        },
                    ],
                    preset: Some("slide_right".to_string()),
                    exit: None,
                    text_animation: None,
                })
            } else {
                Some(AnimationPlan {
                    tracks: vec![AnimationTrack {
                        property: "opacity".to_string(),
                        keyframes: vec![
                            Keyframe {
                                time: 0.0,
                                value: serde_json::json!(0.0),
                            },
                            Keyframe {
                                time: 0.4,
                                value: serde_json::json!(1.0),
                            },
                        ],
                        easing: "ease_in_out".to_string(),
                    }],
                    preset: Some("fade_in".to_string()),
                    exit: None,
                    text_animation: None,
                })
            },
            z_index: 15,
            component_type: None,
            component_data: None,
        }
    }

    fn extract_headline(&self, prompt: &str, _scene_idx: usize) -> String {
        // Try to extract a meaningful headline from the prompt
        let words: Vec<&str> = prompt.split_whitespace().collect();
        if words.len() >= 3 {
            // Take first 4-6 words as headline
            let end = (words.len()).min(6);
            words[..end].join(" ").to_uppercase()
        } else {
            prompt.to_uppercase()
        }
    }

    fn extract_features(&self, prompt: &str) -> Vec<String> {
        // Extract key features/benefits from prompt
        let keywords = [
            "ferramenta",
            "produtividade",
            "criativo",
            "design",
            "vídeo",
            "imagem",
            "ia",
            "automação",
            "workflow",
            "interface",
            "dashboard",
            "analytics",
            "colaboração",
            "nuvem",
            "local",
            "rápido",
            "profissional",
        ];
        let mut features = Vec::new();
        let prompt_lower = prompt.to_lowercase();

        for kw in keywords {
            if prompt_lower.contains(kw) {
                features.push(format!("✨ {}", kw.to_uppercase()));
            }
        }

        if features.is_empty() {
            features = vec![
                "✨ FERRAMENTAS CRIATIVAS".to_string(),
                "⚡ PRODUTIVIDADE IA".to_string(),
                "🎨 DESIGN PROFISSIONAL".to_string(),
            ];
        }

        features
    }

    /// Convert MotionDirectorPlan to MotionComposition for rendering
    pub fn plan_to_composition(&self, plan: &MotionDirectorPlan) -> MotionComposition {
        use crate::engines::motion_fidelity as fid;
        let mut f = fid::Fidelity::default();
        let scenes = plan
            .scenes
            .iter()
            .map(|s| {
                let mut layers = vec![];
                for l in &s.layers {
                    match l.layer_type {
                        LayerType::Group | LayerType::Audio => {
                            f.note(
                                "layer",
                                &l.id,
                                &format!("camada {:?} \"{}\"", l.layer_type, l.name),
                                "unsupported",
                                "Tipo de camada não renderizável pelo MOTION adapter; omitida da composição.",
                            );
                        }
                        _ => layers.push(self.layer_plan_to_layer(l, &mut f)),
                    }
                }
                MotionScene {
                    id: s.id.clone(),
                    title: s.title.clone(),
                    start_time: s.start_time,
                    duration_sec: s.duration_sec,
                    layers,
                    transition_in: fid::map_transition(&s.id, "transição de entrada", s.transition_in.as_ref(), s.duration_sec, &mut f),
                    transition_out: fid::map_transition(&s.id, "transição de saída", s.transition_out.as_ref(), s.duration_sec, &mut f),
                    camera: fid::map_camera(s, &mut f),
                }
            })
            .collect();
        let convert_audio = |track: &AudioTrackPlan, master_volume: f32| {
            let gain = track.volume * master_volume;
            MotionAudioTrack {
                kind: track.kind.clone(),
                file_path: track.asset_path.clone(),
                volume: if gain.is_finite() { gain.clamp(0.0, 1.0) } else { 1.0 },
                loop_audio: track.loop_audio,
                start_time: track.start_time,
                duration_sec: track.duration_sec,
                fade_in_sec: track.fade_in_sec,
                fade_out_sec: track.fade_out_sec,
            }
        };
        let audio_track = plan.audio.as_ref().and_then(|audio| {
            audio.tracks.first().map(|track| convert_audio(track, audio.master_volume))
        });
        let audio_tracks = plan.audio.as_ref().map_or_else(Vec::new, |audio| {
            audio.tracks.iter().skip(1)
                .map(|track| convert_audio(track, audio.master_volume))
                .collect()
        });
        MotionComposition {
            id: format!("motion-{}", uuid::Uuid::new_v4().simple()),
            title: plan.project.title.clone(),
            width: plan.project.width,
            height: plan.project.height,
            fps: plan.project.fps,
            duration_sec: plan.project.duration_sec,
            background_color: plan.project.background_color.clone(),
            scenes,
            audio_track,
            audio_tracks,
            fidelity: f.notes,
        }
    }

    fn layer_plan_to_layer(
        &self,
        plan: &LayerPlan,
        f: &mut crate::engines::motion_fidelity::Fidelity,
    ) -> MotionLayer {
        use crate::engines::motion_fidelity as fid;
        let resolved = resolve_component_type(plan);
        if let Some(diagnostic) = &resolved.diagnostic {
            f.note("layer", &plan.id, "componente", "approximated", diagnostic);
        }
        let comp_type = resolved.id;

        let layer_type_str = match plan.layer_type {
            LayerType::Text => "text".to_string(),
            LayerType::Image => "image".to_string(),
            LayerType::Video => "video".to_string(),
            LayerType::Shape => "shape".to_string(),
            LayerType::Gradient => "gradient".to_string(),
            LayerType::Svg => "svg".to_string(),
            LayerType::Icon => "icon".to_string(),
            LayerType::Screenshot => "screenshot".to_string(),
            LayerType::Chart => "chart".to_string(),
            LayerType::Group => "group".to_string(),
            LayerType::Audio => "audio".to_string(),
        };
        let is_text = matches!(plan.layer_type, LayerType::Text);

        // Entrance: the preset alone is enough (tracks are separate). Timing is relative to the
        // layer start; the adapter adds the layer start itself.
        let animation = plan.animation.as_ref().and_then(|anim| {
            let preset = anim.preset.as_deref()?.trim();
            if preset.is_empty() || preset == "none" {
                return None;
            }
            if !fid::ENTRANCE_PRESETS.contains(&preset) {
                f.note(
                    "layer",
                    &plan.id,
                    &format!("entrada {preset}"),
                    "unsupported",
                    "Preset de entrada sem efeito correspondente no MOTION Core.",
                );
                return None;
            }
            if preset == "glow" {
                f.note(
                    "layer",
                    &plan.id,
                    "entrada glow",
                    "approximated",
                    "O MOTION Core 1.1.1 não tem glow; realizado como fade.",
                );
            }
            let easing = anim
                .tracks
                .first()
                .map(|t| t.easing.as_str())
                .unwrap_or("ease_out");
            Some(MotionAnimation {
                effect: preset.to_string(),
                easing: match fid::map_easing(easing, "layer", &plan.id, f).as_str() {
                    e @ ("linear" | "ease_in" | "ease_out" | "ease_in_out" | "spring"
                    | "bounce") => e.to_string(),
                    _ => "ease_in_out".to_string(),
                },
                duration_sec: (plan.duration_sec * 0.35)
                    .clamp(0.2, 0.9)
                    .min(plan.duration_sec),
                delay_sec: 0.0,
            })
        });
        let (tracks, exit, text_animation) = match plan.animation.as_ref() {
            Some(anim) => (
                fid::map_tracks(&plan.id, anim, f),
                fid::map_exit(&plan.id, anim, plan.duration_sec, f),
                fid::map_text_animation(&plan.id, is_text, anim, f),
            ),
            None => (vec![], None, None),
        };

        MotionLayer {
            id: plan.id.clone(),
            layer_type: layer_type_str,
            name: plan.name.clone(),
            content: plan.content.clone(),
            start_time: plan.start_time,
            duration_sec: plan.duration_sec,
            x: plan.transform.x,
            y: plan.transform.y,
            width: plan.transform.width,
            height: plan.transform.height,
            opacity: plan.transform.opacity,
            scale: plan.transform.scale,
            rotation: plan.transform.rotation,
            color: plan.style.color.clone(),
            asset_id: plan.asset_id.clone(),
            font_size: plan.style.font_size,
            font_family: plan.style.font_family.clone(),
            font_weight: plan.style.font_weight.clone(),
            text_align: plan.style.text_align.clone(),
            animation,
            tracks,
            exit,
            text_animation,
            z_index: plan.z_index,
            background_color: plan.style.background_color.clone(),
            border_radius: plan.style.border_radius,
            border_width: plan.style.border_width,
            border_color: plan.style.border_color.clone(),
            gradient: plan.style.gradient.clone().map(|g| GradientPlan {
                type_: g.type_,
                stops: g
                    .stops
                    .into_iter()
                    .map(|s| GradientStopPlan {
                        color: s.color,
                        position: s.position,
                    })
                    .collect(),
                angle: g.angle,
            }),
            shadow: plan.style.shadow.clone().map(|s| ShadowPlan {
                offset_x: s.offset_x,
                offset_y: s.offset_y,
                blur: s.blur,
                color: s.color,
            }),
            component_type: comp_type,
            component_data: plan.component_data.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SceneConfig {
    title: String,
    duration: f32,
    description: String,
    visual_cue: String,
    camera_movement: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionBriefing {
    pub prompt: String,
    pub title: Option<String>,
    pub project_type: String, // "advertising", "reels", "brand", "explainer", etc.
    pub style: String,
    pub duration_sec: Option<f32>,
    pub fps: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub aspect_ratio: String,
    pub platform: Option<String>,
    pub audience: Option<String>,
    pub brand_identity: Option<String>,
    pub references: Vec<ReferenceInput>,
    /// Agente local escolhido para planejar (claude_code | codex | antigravity | opencode).
    /// `None` ou `"nvidia"` mantém o fluxo original (NVIDIA → plano local).
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub agent_model: Option<String>,
    /// Id para cancelar a execução do agente (`cancel_agent_run`).
    #[serde(default)]
    pub agent_run_id: Option<String>,
    /// Assets aprovados que o planejador pode referenciar. Preenchido pelo backend a partir do
    /// armazenamento (nunca aceito do frontend).
    #[serde(default, skip_deserializing)]
    pub approved_assets: Vec<crate::engines::motion_fidelity::ApprovedAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceInput {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub file_type: String,
    pub purpose: String,
}
