export interface NvidiaKeyStatus {
  has_key: boolean;
  masked_key: string | null;
  validated: boolean;
  last_validated_at: string | null;
}

export interface NvidiaModelInfo {
  id: string;
  name: string;
  category: 'llm' | 'image' | 'video';
  provider: string;
  description: string;
  context_length: number | null;
  supports_streaming: boolean;
  cost_tier: 'free_tier' | 'standard';
}

export interface NvidiaValidationResult {
  valid: boolean;
  message: string;
  available_models: string[];
}

export interface NvidiaImageGenOptions {
  prompt: string;
  negative_prompt?: string;
  style_preset?: string;
  aspect_ratio: string;
  width: number;
  height: number;
  steps?: number;
  cfg_scale?: number;
  seed?: number;
  samples: number;
  model_id?: string;
  references?: ProcessedReference[];
}

export interface NvidiaImageGenResult {
  image_paths: string[];
  prompt: string;
  seed: number;
  model_id: string;
  duration_ms: number;
}

export interface NvidiaVideoGenOptions {
  prompt: string;
  reference_image_path?: string;
  model_id?: string;
  duration_sec: number;
  aspect_ratio: string;
  fps: number;
}

export interface NvidiaVideoGenResult {
  video_path: string;
  duration_sec: number;
  model_id: string;
}

export interface CreativeProject {
  id: string;
  title: string;
  project_type: 'image' | 'motion' | 'video' | 'storyboard';
  aspect_ratio: string;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  prompt: string | null;
  style: string | null;
  model: string | null;
  skills_used: string[];
  data_json: string;
  output_path: string | null;
  thumbnail_path: string | null;
  status: 'draft' | 'rendering' | 'completed' | 'failed';
  created_at: string;
  updated_at: string;
}

export interface CreateProjectPayload {
  title: string;
  project_type: 'image' | 'motion' | 'video' | 'storyboard';
  aspect_ratio: string;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  prompt?: string;
  style?: string;
  model?: string;
  skills_used: string[];
  data_json: string;
}

export interface CreativeAsset {
  id: string;
  project_id: string | null;
  name: string;
  asset_type: 'image' | 'video' | 'audio' | 'font' | 'template' | 'other';
  file_path: string;
  file_size_bytes: number;
  width: number | null;
  height: number | null;
  duration_sec: number | null;
  mime_type: string | null;
  created_at: string;
}

export interface CreativeSkill {
  id: string;
  name: string;
  display_name: string;
  description: string;
  category: 'design' | 'motion' | 'video' | '3d_quality';
  version: string;
  tools: string[];
  limitations: string;
  license: string;
  content_md: string;
  enabled: boolean;
  icon: string;
}

export interface OpenCodeStatus {
  installed: boolean;
  version: string | null;
  binary_path: string | null;
  running: boolean;
  workspace_path: string;
}

export interface MotionComposition {
  id: string;
  title: string;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  background_color: string;
  scenes: MotionScene[];
  audio_track?: MotionAudioTrack;
  audio_tracks?: MotionAudioTrack[];
  /** How each plan instruction was handled (realized / approximated / unsupported). */
  fidelity?: FidelityNote[];
}

export interface FidelityNote {
  scope: 'scene' | 'layer' | 'audio' | 'project' | string;
  id: string;
  instruction: string;
  status: 'realized' | 'approximated' | 'unsupported' | string;
  detail: string;
}

export interface MotionTrack {
  property: 'x' | 'y' | 'scale' | 'rotation' | 'opacity';
  keyframes: { time: number; value: number }[];
  easing: string;
}

export interface MotionExit {
  effect: 'fade_out' | 'slide_up_out' | 'slide_down_out' | 'slide_left_out' | 'slide_right_out' | 'zoom_out';
  duration_sec: number;
  easing: string;
}

export interface MotionTextAnimation {
  mode: 'words' | 'chars' | 'lines';
  effect: 'rise' | 'fade' | 'pop' | 'type';
  stagger_sec: number;
  duration_sec: number;
  easing: string;
}

export interface MotionSceneTransition {
  kind: string;
  duration_sec: number;
  easing: string;
}

export interface MotionCamera {
  kind: 'push_in' | 'pull_out' | 'pan_left' | 'pan_right' | 'tilt_up' | 'tilt_down' | 'drift' | 'ken_burns';
  intensity: number;
  easing: string;
}

export interface MotionStoryboardScene {
  id: string;
  title: string;
  start_time: number;
  duration_sec: number;
  narration?: string | null;
  visual_description: string;
}

export interface MotionSourceAsset {
  id: string;
  name: string;
  file_path: string;
  mime_type: string;
  sha256: string;
}

export interface MotionAgentSource {
  id: string;
  name: string;
  model?: string | null;
  skill: 'explainer-motion' | string;
}

/** Versioned, editable source saved alongside every MOTION render. */
export interface MotionProjectSource {
  schema_version: 1;
  briefing: string;
  original_prompt?: string;
  storyboard: MotionStoryboardScene[];
  scene_graph: MotionComposition;
  assets: MotionSourceAsset[];
  agent: MotionAgentSource;
  authored?: AuthoredPackage | null;
}

export interface MotionRenderProgressEvent {
  project_id: string;
  run_id: string;
  phase: string;
  percentage: number;
  frame: number;
  total_frames: number;
  message: string;
}

export interface MotionRenderCompletedEvent {
  project_id: string;
  run_id: string;
  output_path: string;
}

export interface MotionScene {
  id: string;
  title: string;
  start_time: number;
  duration_sec: number;
  layers: MotionLayer[];
  transition_in?: MotionSceneTransition;
  transition_out?: MotionSceneTransition;
  camera?: MotionCamera;
}

export interface GradientStop {
  color: string;
  position: number;
}
export type GradientStopPlan = GradientStop;

export interface GradientPlan {
  type: string;
  stops: GradientStop[];
  angle: number;
}

export interface ShadowPlan {
  offset_x: number;
  offset_y: number;
  blur: number;
  color: string;
}

export interface MotionLayer {
  id: string;
  layer_type: 'text' | 'image' | 'screenshot' | 'shape' | 'badge' | 'circle' | 'gradient' | 'svg' | 'icon' | 'chart' | 'component' | (string & {});
  name: string;
  content: string;
  start_time: number;
  duration_sec: number;
  x: number;
  y: number;
  width: number;
  height: number;
  opacity: number;
  scale: number;
  rotation: number;
  color: string;
  font_size?: number;
  font_family?: string;
  font_weight?: string;
  text_align?: string;
  asset_id?: string;
  animation?: MotionAnimation;
  tracks?: MotionTrack[];
  exit?: MotionExit;
  text_animation?: MotionTextAnimation;
  z_index: number;
  background_color?: string;
  border_radius?: number;
  border_width?: number;
  border_color?: string;
  gradient?: GradientPlan;
  shadow?: ShadowPlan;
  component_type?: string;
  component_data?: Record<string, unknown>;
}

export interface MotionAnimation {
  effect: 'fade_in' | 'slide_up' | 'zoom_in' | 'bounce' | 'glow' | 'wipe' | 'typewriter' | 'pulse' | string;
  easing: 'linear' | 'ease_in_out' | 'spring' | 'bounce' | 'ease_out' | 'ease_in' | string;
  duration_sec: number;
  delay_sec: number;
}

export interface MotionAudioTrack {
  kind: 'narration' | 'music' | 'sfx' | string;
  file_path: string;
  volume: number;
  loop_audio: boolean;
  start_time: number;
  duration_sec?: number | null;
  fade_in_sec: number;
  fade_out_sec: number;
}

/** Exporter page for a composition, built by the real adapter + MOTION Core (see `motion_preview_html`). */
export interface MotionPreview {
  html: string;
  width: number;
  height: number;
  fps: number;
  durationSec: number;
  components: string[];
  diagnostics: { layer_id?: string; code?: string; kind?: string; message?: string }[];
}

export interface RenderMotionOptions {
  project_id?: string;
  composition_json: string;
  /** Authored package (`toolsondesk-authored@1`) as JSON; composition_json then only carries dimensions. */
  authored_json?: string;
  source_json?: string;
  output_filename: string;
  format: 'mp4' | 'webm' | 'png_sequence';
  quality: 'standard' | 'high' | 'ultra';
}

export interface CreativeTemplate {
  id: string;
  title: string;
  category: string;
  description: string;
  aspect_ratio: string;
  duration_sec: number;
  thumbnail_preview: string;
  default_composition_json: string;
  editable_parameters: TemplateParameter[];
}

export interface TemplateParameter {
  id: string;
  label: string;
  param_type: 'text' | 'color' | 'number' | 'image' | 'select';
  default_value: string;
  current_value: string;
  options?: string[];
  target_layer_id: string;
}

export type AgentAuthStatus =
  | 'not_installed'
  | 'unauthenticated'
  | 'authenticated'
  | 'unverified'
  | 'rate_limited'
  | 'error';

export type AgentAvailability =
  | 'ready'
  | 'unauthenticated'
  | 'auth_unverified'
  | 'not_found'
  | 'other_environment'
  | 'unsupported'
  | 'check_error';

export type AgentKind = 'local' | 'api';

export interface AgentModel {
  id: string;
  name: string;
  description: string | null;
}

export interface AgentInfo {
  id: string;
  name: string;
  binary_path: string | null;
  version: string | null;
  auth_status: AgentAuthStatus;
  account_info: string | null;
  default_model: string | null;
  available_models: AgentModel[];
  supports_streaming: boolean;
  is_subscription: boolean;
  kind: AgentKind;
  availability: AgentAvailability;
  environment: string | null;
  integration: string | null;
  auth_method: string | null;
  detail: string | null;
  warnings: string[];
  login_hint: string | null;
  other_environment_path: string | null;
  selectable: boolean;
}

export interface AgentRunEvent {
  run_id: string;
  kind: 'started' | 'progress' | 'message' | 'completed' | 'failed' | 'canceled';
  text: string | null;
  elapsed_ms: number;
}

export interface EnhancePromptResult {
  original_prompt: string;
  enhanced_prompt: string;
  agent_id: string;
  model: string;
  reasoning: string | null;
  recommended_style: string | null;
  recommended_ratio: string | null;
}

export interface ImageModelCapabilities {
  id: string;
  display_name: string;
  provider: string;
  supports_dimensions: boolean;
  min_steps: number;
  max_steps: number;
  default_steps: number;
  min_cfg: number;
  max_cfg: number;
  default_cfg: number;
  supports_negative_prompt: boolean;
  supported_aspect_ratios: string[];
}

export interface CropArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ImageEditOptions {
  input_path: string;
  output_path?: string;
  crop?: CropArea;
  rotate_deg?: number;
  flip_h?: boolean;
  flip_v?: boolean;
  brightness?: number;
  contrast?: number;
  saturation?: number;
  resize_width?: number;
  resize_height?: number;
  format?: 'png' | 'jpeg';
}

export interface ImageEditResult {
  output_path: string;
  width: number;
  height: number;
  file_size_bytes: number;
}

export type ReferenceFileType =
  | 'image'
  | 'pdf'
  | 'docx'
  | 'text'
  | 'markdown'
  | 'data'
  | 'svg'
  | 'other';

export type ReferencePurpose =
  | 'product'
  | 'style'
  | 'composition'
  | 'lighting'
  | 'character'
  | 'brand_identity'
  | 'instructions'
  | 'additional_context';

export interface ReferenceCompatibility {
  agent_compatible: boolean;
  image_model_compatible: boolean;
  mode: string;
  notes: string;
}

export interface ProcessedReference {
  id: string;
  file_path: string;
  file_name: string;
  file_size_bytes: number;
  file_type: ReferenceFileType;
  mime_type: string;
  purpose: ReferencePurpose;
  preview_data_url: string | null;
  width: number | null;
  height: number | null;
  page_count: number | null;
  extracted_text: string | null;
  extraction_status: string;
  compatibility: ReferenceCompatibility;
}

export interface GenerationMetadata {
  id: string;
  project_id: string | null;
  provider: string;
  model: string;
  modality: string;
  prompt: string;
  enhanced_prompt: string | null;
  agent_used: string | null;
  negative_prompt: string | null;
  operation: string;
  parameters_json: string | null;
  output_path: string | null;
  references: ProcessedReference[];
  duration_ms: number;
  status: string;
  created_at: string;
}

// Motion Director Types (Mission 10)
export interface MotionDirectorPlan {
  project: MotionProjectPlan;
  scenes: ScenePlan[];
  audio?: AudioPlan;
  metadata: PlanMetadata;
  brief_fidelity?: BriefFidelity;
}

export interface UnverifiedClaim {
  scene_id: string;
  layer_id: string;
  text: string;
  reason: string;
}

export interface BriefFidelity {
  facts_used: string[];
  suggestions: string[];
  open_questions: string[];
  asset_requests: string[];
  unverified_claims: UnverifiedClaim[];
}

export interface ApprovedAsset {
  id: string;
  name: string;
  kind: 'image' | 'audio' | 'video' | string;
  file_path: string;
}

export interface AssetPendency {
  scene_id: string | null;
  layer_id: string | null;
  layer_name: string;
  required_kind: 'image' | 'audio' | 'video' | string;
  requested_asset_id: string | null;
  reason: string;
  suggested_generator?: string;
}

export interface MotionAssetAudit {
  pendencies: AssetPendency[];
  approved: ApprovedAsset[];
}

export interface MotionProjectPlan {
  title: string;
  concept: string;
  style: string;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  background_color: string;
  color_palette: string[];
  typography: TypographyPlan;
}

export interface TypographyPlan {
  primary_font: string;
  secondary_font: string;
  heading_size: number;
  body_size: number;
  accent_color: string;
}

export interface ScenePlan {
  id: string;
  order: number;
  title: string;
  duration_sec: number;
  start_time: number;
  description: string;
  visual_cue: string;
  narration?: string | null;
  camera_movement?: string;
  layers: LayerPlan[];
  transition_in?: TransitionPlan;
  transition_out?: TransitionPlan;
}

export type LayerType = 
  | 'text' | 'image' | 'video' | 'shape' | 'gradient' 
  | 'svg' | 'icon' | 'screenshot' | 'chart' | 'group' | 'audio';

export interface LayerPlan {
  id: string;
  layer_type: LayerType;
  name: string;
  content: string;
  asset_id?: string;
  start_time: number;
  duration_sec: number;
  transform: TransformPlan;
  style: StylePlan;
  animation?: AnimationPlan;
  component_type?: string | null;
  component_data?: Record<string, unknown> | null;
  z_index: number;
}

export interface TransformPlan {
  x: number;
  y: number;
  width: number;
  height: number;
  rotation: number;
  scale: number;
  opacity: number;
  anchor_x: number;
  anchor_y: number;
}

export interface StylePlan {
  color: string;
  background_color?: string;
  font_size?: number;
  font_family?: string;
  font_weight?: string;
  text_align?: string;
  line_height?: number;
  letter_spacing?: number;
  border_radius?: number;
  border_width?: number;
  border_color?: string;
  shadow?: ShadowPlan;
  gradient?: GradientPlan;
}


export interface AnimationPlan {
  tracks: AnimationTrack[];
  preset?: string;
  exit?: { effect: string; duration_sec?: number; easing?: string } | null;
  text_animation?: { mode: string; effect: string; stagger_sec?: number; duration_sec?: number; easing?: string } | null;
}

export interface AnimationTrack {
  property: string;
  keyframes: Keyframe[];
  easing: string;
}

export interface Keyframe {
  time: number;
  value: number | string;
}

export interface TransitionPlan {
  type: string;
  duration_sec: number;
  easing: string;
  direction?: string;
}

export interface AudioPlan {
  tracks: AudioTrackPlan[];
  master_volume: number;
}

export interface AudioTrackPlan {
  id: string;
  name: string;
  kind?: 'narration' | 'music' | 'sfx' | string;
  asset_path: string;
  start_time: number;
  duration_sec?: number;
  volume: number;
  fade_in_sec: number;
  fade_out_sec: number;
  loop_audio: boolean;
}

export interface PlanMetadata {
  created_at: string;
  generator: string;
  skills_used: string[];
  references_used: string[];
  version: string;
}

// Briefing Input
export interface MotionBriefing {
  prompt: string;
  title?: string;
  project_type: string;
  style: string;
  duration_sec?: number;
  fps?: number;
  width?: number;
  height?: number;
  aspect_ratio: string;
  platform?: string;
  audience?: string;
  brand_identity?: string;
  references: ReferenceInput[];
  /** Agente local (claude_code | codex | antigravity | opencode). Ausente/"nvidia" = fluxo original. */
  agent_id?: string;
  agent_model?: string;
  agent_run_id?: string;
}

export interface ReferenceInput {
  id: string;
  file_path: string;
  file_name: string;
  file_type: string;
  purpose: string;
}

export type CreativeStudioTab =
  | 'overview'
  | 'image-studio'
  | 'motion-studio'
  | 'video-studio'
  | 'skills'
  | 'projects'
  | 'assets'
  | 'settings';

/** Official MOTION Studio Skill used by the planner (verified against the runtime package). */
export interface MotionSkillStatus {
  available: boolean;
  name: string;
  version: string | null;
  sha256: string | null;
  package: string | null;
}

export type SvgGeneratorKind = 'perspective_grid' | 'line_grid' | 'dot_grid' | 'particle_field' | 'orbit_rings';

export interface MotionValidationIssue {
  code: string;
  message: string;
  scene_id: string | null;
  layer_id: string | null;
  recovery: ('generate_svg' | 'replace_with_asset' | 'remove_layer' | string)[];
  suggested_generator?: SvgGeneratorKind | string;
  suggested_icon?: string;
}

export interface MotionValidation {
  status: 'PASS' | 'FAIL';
  issues: MotionValidationIssue[];
}

export interface AuthoredPackage {
  schema: 'toolsondesk-authored@1';
  title: string;
  producer_skill?: string | null;
  width: number;
  height: number;
  fps: number;
  duration_sec: number;
  background: string;
  styles: string;
  markup: string;
  script: string;
  scenes?: { id: string; start: number; end: number; purpose?: string }[];
  holds?: { start: number; end: number; intentional: boolean }[];
}

export interface AuthoredGeneration {
  package: AuthoredPackage;
  producer_skill: string;
  skills_used: string[];
  agent_id: string;
  model?: string | null;
}

export interface ProducerSkillInfo {
  name: string;
  available: boolean;
  version: string | null;
  sha256: string | null;
}

export interface CriticRepair {
  kind: 'anchor_center_to_corner' | 'shape_kind_from_content' | 'move_into_safe_area' | 'set_color' | 'widen_text_box' | string;
  safe: boolean;
  summary: string;
  layers?: string[];
  shape?: string;
  x?: number;
  y?: number;
  width?: number;
  color?: string;
}

export interface CriticIssue {
  code: string;
  severity: 'error' | 'warning' | 'info';
  scene_id: string | null;
  layer_id: string | null;
  time_range: [number, number] | null;
  detail: string;
  repair: CriticRepair | null;
}

export interface CriticReport {
  status: 'PASS' | 'WARN' | 'FAIL' | 'ERROR';
  issues: CriticIssue[];
  applied: { round: number; code: string; layer_id: string | null; repair: CriticRepair }[];
  composition: MotionComposition | null;
  note?: string;
  authored?: boolean;
  error?: string;
}
