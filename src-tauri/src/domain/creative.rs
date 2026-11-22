use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaKeyStatus {
    pub has_key: bool,
    pub masked_key: Option<String>,
    pub validated: bool,
    pub last_validated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaModelInfo {
    pub id: String,
    pub name: String,
    pub category: String, // "llm", "image", "video"
    pub provider: String,
    pub description: String,
    pub context_length: Option<u32>,
    pub supports_streaming: bool,
    pub cost_tier: String, // "free_tier", "standard"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageModelCapabilities {
    /// Serialized as `id`/`display_name`: the contract consumed by the frontend
    /// (`ImageModelCapabilities` in src/types/creative.ts). A drift here (fields missing on the
    /// wire) is what made `cfgScale` undefined in the Image Studio.
    #[serde(rename = "id")]
    pub model_id: String,
    #[serde(rename = "display_name")]
    pub name: String,
    pub provider: String,
    pub supported_aspect_ratios: Vec<String>,
    pub supports_dimensions: bool,
    pub min_steps: u32,
    pub max_steps: u32,
    pub default_steps: u32,
    /// Guidance scale range accepted by the model endpoint.
    pub min_cfg: f32,
    pub max_cfg: f32,
    pub default_cfg: f32,
    pub supports_negative_prompt: bool,
    pub supports_reference_image: bool,
    pub reference_mode: String, // "none", "example_id_only", "user_image"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CropArea {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageEditOptions {
    pub source_path: String,
    pub output_path: Option<String>,
    pub crop: Option<CropArea>,
    pub resize_width: Option<u32>,
    pub resize_height: Option<u32>,
    pub rotate_deg: Option<i32>,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub brightness: Option<i32>,
    pub contrast: Option<f32>,
    pub saturation: Option<f32>,
    pub output_format: Option<String>,
    pub quality: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageEditResult {
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceFileType {
    Image,
    Pdf,
    Docx,
    Text,
    Markdown,
    Data,
    Svg,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferencePurpose {
    Product,
    Style,
    Composition,
    Lighting,
    Character,
    BrandIdentity,
    Instructions,
    AdditionalContext,
}

impl Default for ReferencePurpose {
    fn default() -> Self {
        ReferencePurpose::Product
    }
}

impl ReferencePurpose {
    pub fn display_label(&self) -> &'static str {
        match self {
            ReferencePurpose::Product => "Referência de produto",
            ReferencePurpose::Style => "Referência de estilo",
            ReferencePurpose::Composition => "Referência de composição",
            ReferencePurpose::Lighting => "Referência de iluminação",
            ReferencePurpose::Character => "Referência de personagem",
            ReferencePurpose::BrandIdentity => "Identidade visual",
            ReferencePurpose::Instructions => "Documento de instruções",
            ReferencePurpose::AdditionalContext => "Contexto adicional",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReferenceCompatibility {
    pub agent_compatible: bool,
    pub image_model_compatible: bool,
    pub mode: String, // "multimodal_vision", "text_extraction", "metadata_only", "unsupported"
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedReference {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub file_size_bytes: u64,
    pub file_type: ReferenceFileType,
    pub mime_type: String,
    pub purpose: ReferencePurpose,
    pub preview_data_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub page_count: Option<u32>,
    pub extracted_text: Option<String>,
    pub extraction_status: String, // "ready", "no_text_layer", "scanned_pdf_ocr_unavailable", "read_error"
    pub compatibility: ReferenceCompatibility,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationMetadata {
    pub id: String,
    pub project_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub modality: String,
    pub prompt: String,
    pub enhanced_prompt: Option<String>,
    pub agent_used: Option<String>,
    pub negative_prompt: Option<String>,
    pub operation: String,
    pub parameters_json: Option<String>,
    pub output_path: Option<String>,
    pub references: Vec<ProcessedReference>,
    pub duration_ms: u64,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaImageGenOptions {
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub style_preset: Option<String>,
    pub aspect_ratio: String, // "1:1", "16:9", "9:16", "4:3", etc.
    pub width: u32,
    pub height: u32,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub seed: Option<u64>,
    pub samples: u32,
    pub model_id: Option<String>,
    pub references: Option<Vec<ProcessedReference>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaImageGenResult {
    pub image_paths: Vec<String>,
    pub prompt: String,
    pub seed: u64,
    pub model_id: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaVideoGenOptions {
    pub prompt: String,
    pub reference_image_path: Option<String>,
    pub model_id: Option<String>,
    pub duration_sec: u32,
    pub aspect_ratio: String,
    pub fps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NvidiaVideoGenResult {
    pub video_path: String,
    pub duration_sec: u32,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeProject {
    pub id: String,
    pub title: String,
    pub project_type: String, // "image", "motion", "video", "storyboard"
    pub aspect_ratio: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    pub prompt: Option<String>,
    pub style: Option<String>,
    pub model: Option<String>,
    pub skills_used: Vec<String>,
    pub data_json: String,
    pub output_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub status: String, // "draft", "rendering", "completed", "failed"
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProjectPayload {
    pub title: String,
    pub project_type: String,
    pub aspect_ratio: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    pub prompt: Option<String>,
    pub style: Option<String>,
    pub model: Option<String>,
    pub skills_used: Vec<String>,
    pub data_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeAsset {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub asset_type: String, // "image", "video", "audio", "font", "template"
    pub file_path: String,
    pub file_size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_sec: Option<f32>,
    pub mime_type: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeGenerationHistoryEntry {
    pub id: String,
    pub project_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub modality: String, // "image", "motion", "video", "llm"
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub parameters_json: Option<String>,
    pub output_path: Option<String>,
    pub duration_ms: u64,
    pub status: String,
    pub error: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeSkill {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub description: String,
    pub category: String, // "design", "motion", "video", "3d_quality"
    pub version: String,
    pub tools: Vec<String>,
    pub limitations: String,
    pub license: String,
    pub content_md: String,
    pub enabled: bool,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenCodeStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub binary_path: Option<String>,
    pub running: bool,
    pub workspace_path: String,
}

/// Stable source envelope kept editable independently from generated video artifacts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionProjectSource {
    pub schema_version: u32,
    pub briefing: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_prompt: Option<String>,
    pub storyboard: Vec<MotionStoryboardScene>,
    pub scene_graph: MotionComposition,
    pub assets: Vec<MotionSourceAsset>,
    pub agent: MotionAgentSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionStoryboardScene {
    pub id: String,
    pub title: String,
    pub start_time: f32,
    pub duration_sec: f32,
    pub narration: Option<String>,
    pub visual_description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionSourceAsset {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub mime_type: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionAgentSource {
    pub id: String,
    pub name: String,
    pub model: Option<String>,
    pub skill: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionComposition {
    pub id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_sec: f32,
    pub background_color: String,
    pub scenes: Vec<MotionScene>,
    pub audio_track: Option<MotionAudioTrack>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub audio_tracks: Vec<MotionAudioTrack>,
    /// How each creative instruction of the plan was handled (realized / approximated /
    /// unsupported). Unsupported instructions are listed here, never silently dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fidelity: Vec<FidelityNote>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionScene {
    pub id: String,
    pub title: String,
    pub start_time: f32,
    pub duration_sec: f32,
    pub layers: Vec<MotionLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_in: Option<MotionSceneTransition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_out: Option<MotionSceneTransition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<MotionCamera>,
}

/// Keyframe of a layer track; `time` is 0..1 of the layer duration. Units: `x`/`y` absolute
/// position relative to the canvas (same unit as `MotionLayer::x`), `scale` absolute scale,
/// `rotation` absolute degrees, `opacity` 0..1 multiplier.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionKeyframe {
    pub time: f32,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionTrack {
    pub property: String, // x | y | scale | rotation | opacity
    pub keyframes: Vec<MotionKeyframe>,
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionExit {
    pub effect: String, // fade_out | slide_{up,down,left,right}_out | zoom_out
    pub duration_sec: f32,
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionTextAnimation {
    pub mode: String,   // words | chars | lines
    pub effect: String, // rise | fade | pop | type
    pub stagger_sec: f32,
    pub duration_sec: f32,
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionSceneTransition {
    /// fade | slide_{left,right,up,down} | zoom | wipe_{left,right,up,down}
    pub kind: String,
    pub duration_sec: f32,
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MotionCamera {
    /// push_in | pull_out | pan_left | pan_right | tilt_up | tilt_down | drift | ken_burns
    pub kind: String,
    pub intensity: f32,
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FidelityNote {
    pub scope: String, // "scene" | "layer" | "audio" | "project"
    pub id: String,
    pub instruction: String,
    pub status: String, // "realized" | "approximated" | "unsupported"
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowPlan {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientStopPlan {
    pub color: String,
    pub position: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientPlan {
    #[serde(rename = "type")]
    pub type_: String, // "linear" | "radial"
    pub stops: Vec<GradientStopPlan>,
    pub angle: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionLayer {
    pub id: String,
    pub layer_type: String, // "text", "image", "shape", "badge", "gradient", "svg"
    pub name: String,
    pub content: String,
    pub start_time: f32,
    pub duration_sec: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub opacity: f32,
    pub scale: f32,
    pub rotation: f32,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    pub font_size: Option<f32>,
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    pub animation: Option<MotionAnimation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<MotionTrack>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<MotionExit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_animation: Option<MotionTextAnimation>,
    pub z_index: i32,
    // Extended style properties (from LayerPlan conversion)
    pub background_color: Option<String>,
    pub border_radius: Option<f32>,
    pub border_width: Option<f32>,
    pub border_color: Option<String>,
    pub gradient: Option<GradientPlan>,
    pub shadow: Option<ShadowPlan>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionAnimation {
    pub effect: String, // "fade_in", "slide_up", "zoom_in", "bounce", "glow", "wipe"
    pub easing: String, // "linear", "ease_in_out", "spring", "bounce"
    pub duration_sec: f32,
    pub delay_sec: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MotionAudioTrack {
    #[serde(default = "default_motion_audio_kind")]
    pub kind: String,
    pub file_path: String,
    pub volume: f32,
    pub loop_audio: bool,
    #[serde(default)]
    pub start_time: f32,
    #[serde(default)]
    pub duration_sec: Option<f32>,
    #[serde(default)]
    pub fade_in_sec: f32,
    #[serde(default)]
    pub fade_out_sec: f32,
}

fn default_motion_audio_kind() -> String {
    "music".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderMotionOptions {
    pub project_id: Option<String>,
    pub composition_json: String,
    #[serde(default)]
    pub source_json: Option<String>,
    pub output_filename: String,
    pub format: String,  // "mp4", "webm", "png_sequence"
    pub quality: String, // "standard", "high", "ultra"
    /// Authored composition package (producer agent output, `toolsondesk-authored@1`). When set,
    /// `composition_json` only carries dimensions/duration and the page is built from the package
    /// (validated, CSP-locked) instead of the Scene Graph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderCompositeVideoOptions {
    pub project_id: Option<String>,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub scenes_json: String,
    pub background_audio_path: Option<String>,
    pub audio_volume: Option<f32>,
    pub output_filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeTemplate {
    pub id: String,
    pub title: String,
    pub category: String,
    pub description: String,
    pub aspect_ratio: String,
    pub duration_sec: f32,
    pub thumbnail_preview: String,
    pub default_composition_json: String,
    pub editable_parameters: Vec<TemplateParameter>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateParameter {
    pub id: String,
    pub label: String,
    pub param_type: String, // "text", "color", "number", "image", "select"
    pub default_value: String,
    pub current_value: String,
    pub options: Option<Vec<String>>,
    pub target_layer_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeBriefing {
    pub goal: String,
    pub niche: String,
    pub tone: String,
    pub format: String, // "reels", "story", "feed", "youtube", "ads", "brand"
    pub headline: String,
    pub offer: String,
    pub duration_sec: f32,
    pub aspect_ratio: String, // "9:16", "16:9", "1:1", "4:5"
    pub target_audience: Option<String>,
    pub brand_colors: Option<Vec<String>>,
    pub brand_font: Option<String>,
    pub logo_path: Option<String>,
    pub cta_text: Option<String>,
    pub cta_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneGeneratorInput {
    pub briefing: CreativeBriefing,
    pub enabled_skills: Vec<CreativeSkill>,
    pub references: Vec<ProcessedReference>,
    pub template: Option<CreativeTemplate>,
}
