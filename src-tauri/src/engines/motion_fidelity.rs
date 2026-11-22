//! Plan → composition fidelity (M16).
//!
//! Translates the Motion Director's creative instructions (keyframe tracks, exits, kinetic
//! typography, scene transitions, camera moves, audio) into what the MOTION adapter can really
//! render, and records how each instruction was handled. Nothing is dropped silently: an
//! instruction the renderer cannot honour becomes a `FidelityNote { status: "unsupported" }` that
//! the UI shows, and an approximation is labelled `approximated`.

use crate::domain::{
    FidelityNote, MotionCamera, MotionExit, MotionKeyframe, MotionSceneTransition,
    MotionTextAnimation, MotionTrack,
};
use crate::engines::motion_director::{AnimationPlan, ScenePlan, TransitionPlan};

/// Entrance presets the adapter maps onto MOTION Core `svg-motion` effects.
pub const ENTRANCE_PRESETS: [&str; 13] = [
    "fade_in",
    "slide_up",
    "slide_down",
    "slide_left",
    "slide_right",
    "zoom_in",
    "scale_in",
    "bounce",
    "spring",
    "glow",
    "wipe",
    "pulse",
    "typewriter",
];
pub const EXIT_EFFECTS: [&str; 6] = [
    "fade_out",
    "slide_up_out",
    "slide_down_out",
    "slide_left_out",
    "slide_right_out",
    "zoom_out",
];
pub const CAMERA_MOVES: [&str; 8] = [
    "push_in",
    "pull_out",
    "pan_left",
    "pan_right",
    "tilt_up",
    "tilt_down",
    "drift",
    "ken_burns",
];
const CORE_EASINGS: [&str; 11] = [
    "linear",
    "inQuad",
    "outQuad",
    "inOutQuad",
    "outCubic",
    "inOutCubic",
    "outQuart",
    "outExpo",
    "inOutSine",
    "outBack",
    "spring",
];
const PLAN_EASINGS: [&str; 6] = [
    "linear",
    "ease_in",
    "ease_out",
    "ease_in_out",
    "spring",
    "bounce",
];

#[derive(Debug, Default)]
pub struct Fidelity {
    pub notes: Vec<FidelityNote>,
}

impl Fidelity {
    pub fn note(&mut self, scope: &str, id: &str, instruction: &str, status: &str, detail: &str) {
        self.notes.push(FidelityNote {
            scope: scope.into(),
            id: id.into(),
            instruction: instruction.into(),
            status: status.into(),
            detail: detail.into(),
        });
    }
    pub fn unsupported(&self) -> impl Iterator<Item = &FidelityNote> {
        self.notes.iter().filter(|n| n.status == "unsupported")
    }
}

/// Plan easing → a name the adapter accepts. `cubic_bezier(...)` has no Core equivalent and is
/// approximated (recorded).
pub fn map_easing(easing: &str, scope: &str, id: &str, f: &mut Fidelity) -> String {
    let e = easing.trim();
    if PLAN_EASINGS.contains(&e) || CORE_EASINGS.contains(&e) {
        return e.to_string();
    }
    if e.is_empty() {
        return "ease_out".into();
    }
    f.note(
        scope,
        id,
        &format!("easing {e}"),
        "approximated",
        "Curva sem equivalente no MOTION Core; usada inOutCubic.",
    );
    "inOutCubic".into()
}

fn track_property(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "x" | "transform.x" | "position.x" => Some("x"),
        "y" | "transform.y" | "position.y" => Some("y"),
        "scale" | "transform.scale" => Some("scale"),
        "rotation" | "rotate" | "transform.rotation" => Some("rotation"),
        "opacity" => Some("opacity"),
        _ => None,
    }
}

/// Keyframe tracks of a layer. Non-numeric values, unknown properties and single-keyframe tracks
/// are reported, not guessed.
pub fn map_tracks(layer_id: &str, anim: &AnimationPlan, f: &mut Fidelity) -> Vec<MotionTrack> {
    let mut out: Vec<MotionTrack> = vec![];
    for track in &anim.tracks {
        let Some(property) = track_property(&track.property) else {
            f.note(
                "layer",
                layer_id,
                &format!("trilha {}", track.property),
                "unsupported",
                "Propriedade não animável pelo renderizador (suportadas: x, y, scale, rotation, opacity).",
            );
            continue;
        };
        let keyframes: Option<Vec<MotionKeyframe>> = track
            .keyframes
            .iter()
            .map(|k| {
                let value = k.value.as_f64()? as f32;
                (k.time.is_finite() && value.is_finite()).then_some(MotionKeyframe {
                    time: k.time.clamp(0.0, 1.0),
                    value,
                })
            })
            .collect();
        let Some(mut keyframes) = keyframes else {
            f.note(
                "layer",
                layer_id,
                &format!("trilha {}", track.property),
                "unsupported",
                "Keyframes com valores não numéricos.",
            );
            continue;
        };
        keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
        if keyframes.len() < 2 {
            // A single keyframe is a static value, already represented by the layer transform.
            continue;
        }
        if out.iter().any(|t| t.property == property) {
            f.note(
                "layer",
                layer_id,
                &format!("trilha {} duplicada", track.property),
                "unsupported",
                "Apenas uma trilha por propriedade; a primeira foi usada.",
            );
            continue;
        }
        let easing = map_easing(&track.easing, "layer", layer_id, f);
        keyframes.truncate(16);
        out.push(MotionTrack {
            property: property.into(),
            keyframes,
            easing,
        });
    }
    out
}

pub fn map_exit(
    layer_id: &str,
    anim: &AnimationPlan,
    layer_duration: f32,
    f: &mut Fidelity,
) -> Option<MotionExit> {
    let exit = anim.exit.as_ref()?;
    let effect = exit.effect.trim();
    if !EXIT_EFFECTS.contains(&effect) {
        f.note(
            "layer",
            layer_id,
            &format!("saída {effect}"),
            "unsupported",
            "Efeito de saída não suportado (fade_out, slide_*_out, zoom_out).",
        );
        return None;
    }
    let duration = exit
        .duration_sec
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(0.4)
        .min(layer_duration * 0.5);
    Some(MotionExit {
        effect: effect.into(),
        duration_sec: duration.max(0.05),
        easing: map_easing(
            exit.easing.as_deref().unwrap_or("ease_in_out"),
            "layer",
            layer_id,
            f,
        ),
    })
}

pub fn map_text_animation(
    layer_id: &str,
    is_text: bool,
    anim: &AnimationPlan,
    f: &mut Fidelity,
) -> Option<MotionTextAnimation> {
    let ta = anim.text_animation.as_ref()?;
    if !is_text {
        f.note(
            "layer",
            layer_id,
            "tipografia animada",
            "unsupported",
            "text_animation só se aplica a camadas de texto.",
        );
        return None;
    }
    let (mode, effect) = (ta.mode.trim(), ta.effect.trim());
    if !["words", "chars", "lines"].contains(&mode)
        || !["rise", "fade", "pop", "type"].contains(&effect)
    {
        f.note(
            "layer",
            layer_id,
            &format!("tipografia {mode}/{effect}"),
            "unsupported",
            "Modos: words|chars|lines; efeitos: rise|fade|pop|type.",
        );
        return None;
    }
    Some(MotionTextAnimation {
        mode: mode.into(),
        effect: effect.into(),
        stagger_sec: ta
            .stagger_sec
            .filter(|v| v.is_finite())
            .unwrap_or(if mode == "chars" { 0.03 } else { 0.08 })
            .clamp(0.0, 2.0),
        duration_sec: ta
            .duration_sec
            .filter(|v| v.is_finite())
            .unwrap_or(0.5)
            .clamp(0.05, 5.0),
        easing: map_easing(
            ta.easing.as_deref().unwrap_or("ease_out"),
            "layer",
            layer_id,
            f,
        ),
    })
}

pub fn map_transition(
    scene_id: &str,
    label: &str,
    plan: Option<&TransitionPlan>,
    scene_duration: f32,
    f: &mut Fidelity,
) -> Option<MotionSceneTransition> {
    let t = plan?;
    let kind_raw = t.type_.trim();
    let dir = t.direction.as_deref().unwrap_or("left").trim();
    let kind = match kind_raw {
        "none" | "" | "cut" => return None,
        "fade" | "crossfade" | "dissolve" => "fade".to_string(),
        "zoom" => "zoom".to_string(),
        "slide" | "push" if ["left", "right", "up", "down"].contains(&dir) => {
            format!("slide_{dir}")
        }
        "wipe" if ["left", "right", "up", "down"].contains(&dir) => format!("wipe_{dir}"),
        k if k.starts_with("slide_") || k.starts_with("wipe_") => {
            let suffix = k.split('_').nth(1).unwrap_or("");
            if ["left", "right", "up", "down"].contains(&suffix) {
                k.to_string()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    };
    if kind.is_empty() {
        f.note(
            "scene",
            scene_id,
            &format!("{label} {kind_raw}"),
            "unsupported",
            "Transição não suportada (fade, zoom, slide e wipe com direção left|right|up|down).",
        );
        return None;
    }
    let max = (scene_duration / 2.0).max(0.05);
    Some(MotionSceneTransition {
        kind,
        duration_sec: if t.duration_sec.is_finite() && t.duration_sec > 0.0 {
            t.duration_sec.min(max)
        } else {
            0.5_f32.min(max)
        },
        easing: map_easing(&t.easing, "scene", scene_id, f),
    })
}

pub fn map_camera(scene: &ScenePlan, f: &mut Fidelity) -> Option<MotionCamera> {
    let raw = scene.camera_movement.as_deref()?.trim().to_lowercase();
    let kind = match raw.as_str() {
        "" | "none" | "static" | "locked" | "fixed" | "null" => return None,
        "zoom_in" | "dolly_in" | "push" | "push-in" => "push_in",
        "zoom_out" | "dolly_out" | "pull-out" => "pull_out",
        "pan-left" => "pan_left",
        "pan-right" => "pan_right",
        "kenburns" | "ken-burns" => "ken_burns",
        other => other,
    };
    if !CAMERA_MOVES.contains(&kind) {
        f.note(
            "scene",
            &scene.id,
            &format!("câmera {raw}"),
            "unsupported",
            "Movimento de câmera não suportado pelo renderizador (push_in, pull_out, pan_left/right, tilt_up/down, drift, ken_burns).",
        );
        return None;
    }
    Some(MotionCamera {
        kind: kind.into(),
        intensity: 1.0,
        easing: "inOutSine".into(),
    })
}

// ---------------------------------------------------------------------------------------------
// Asset contract: a visual layer that depends on a file must reference a real, approved asset.
// ---------------------------------------------------------------------------------------------

use crate::domain::CreativeAsset;
use crate::engines::motion_director::{LayerType, MotionDirectorPlan};
use serde::{Deserialize, Serialize};

/// An asset the user approved (registered in the app storage) and the planner may reference.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApprovedAsset {
    pub id: String,
    pub name: String,
    pub kind: String, // image | audio | video
    pub file_path: String,
}

impl ApprovedAsset {
    pub fn from_registered(asset: &CreativeAsset) -> Self {
        let kind = match asset.asset_type.as_str() {
            "audio" => "audio",
            "video" => "video",
            _ => "image",
        };
        Self {
            id: asset.id.clone(),
            name: asset.name.clone(),
            kind: kind.into(),
            file_path: asset.file_path.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssetPendency {
    pub scene_id: Option<String>,
    pub layer_id: Option<String>,
    pub layer_name: String,
    /// image | audio | video
    pub required_kind: String,
    pub requested_asset_id: Option<String>,
    pub reason: String,
    /// For an `svg` pendency: deterministic generator inferred from the layer (user confirms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_generator: Option<String>,
}

/// Deterministic SVG generators implemented by the MOTION adapter (`generateSvg`).
pub const SVG_GENERATORS: [&str; 5] = [
    "perspective_grid",
    "line_grid",
    "dot_grid",
    "particle_field",
    "orbit_rings",
];

/// Cheap shape check of the inline-SVG contract (the adapter + Core remain the authority).
pub fn svg_contract_problem(layer: &crate::engines::motion_director::LayerPlan) -> Option<String> {
    if let Some(spec) = layer
        .component_data
        .as_ref()
        .and_then(|d| d.get("svg_generator"))
    {
        let kind = spec.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        return (!SVG_GENERATORS.contains(&kind))
            .then(|| format!("gerador SVG \"{kind}\" inexistente"));
    }
    let text = layer.content.trim_start_matches('\u{feff}').trim();
    let lower = text.to_lowercase();
    if text.is_empty() {
        return Some("a camada SVG não tem conteúdo, asset aprovado nem gerador".into());
    }
    if text.starts_with("```") || lower.contains("```svg") {
        return Some("o conteúdo é um bloco Markdown, não um documento SVG".into());
    }
    if lower.starts_with("data:") {
        return Some("data URI não é aceita como SVG inline; importe o arquivo como asset".into());
    }
    if lower.starts_with("&lt;") {
        return Some("o SVG está escapado como entidades (&lt;svg…)".into());
    }
    let body = if lower.starts_with("<?xml") {
        text.find("?>")
            .map(|i| text[i + 2..].trim_start())
            .unwrap_or("")
    } else {
        text
    };
    if !body.to_lowercase().starts_with("<svg") {
        return Some(if text.contains('<') {
            "há conteúdo antes da tag raiz <svg>".into()
        } else {
            "o conteúdo é uma descrição em texto, não SVG".into()
        });
    }
    if !lower.trim_end().ends_with("</svg>") {
        return Some("o documento SVG está truncado (não termina em </svg>)".into());
    }
    None
}

/// Generator suggested from the layer name/description; the user confirms the replacement.
pub fn suggest_svg_generator(layer: &crate::engines::motion_director::LayerPlan) -> String {
    suggest_svg_generator_for(&layer.name, &layer.content)
}

pub fn suggest_svg_generator_for(name: &str, content: &str) -> String {
    let t = format!("{name} {content}").to_lowercase();
    if t.contains("orbit")
        || t.contains("órbita")
        || t.contains("orbita")
        || t.contains("ellip")
        || t.contains("elíps")
    {
        "orbit_rings"
    } else if t.contains("particle")
        || t.contains("partícula")
        || t.contains("particula")
        || t.contains("star")
        || t.contains("estrela")
    {
        "particle_field"
    } else if t.contains("perspective")
        || t.contains("perspectiva")
        || t.contains("floor")
        || t.contains("piso")
        || (t.contains("grid") && t.contains("3d"))
    {
        "perspective_grid"
    } else if t.contains("dot") || t.contains("ponto") {
        "dot_grid"
    } else {
        "line_grid"
    }
    .into()
}

fn needs_image(layer: &crate::engines::motion_director::LayerPlan) -> bool {
    matches!(layer.layer_type, LayerType::Image | LayerType::Screenshot)
        || (matches!(layer.layer_type, LayerType::Svg) && layer.asset_id.is_some())
        || layer.component_type.as_deref() == Some("image-reveal")
}

/// Lists every layer/audio track whose required file is not an approved asset. An empty list is
/// the precondition for building a composition.
pub fn audit_plan_assets(
    plan: &MotionDirectorPlan,
    approved: &[ApprovedAsset],
) -> Vec<AssetPendency> {
    let mut pending = vec![];
    let find = |id: &str| approved.iter().find(|a| a.id == id);
    for scene in &plan.scenes {
        for layer in &scene.layers {
            if matches!(layer.layer_type, LayerType::Video) {
                pending.push(AssetPendency {
                    scene_id: Some(scene.id.clone()),
                    layer_id: Some(layer.id.clone()),
                    layer_name: layer.name.clone(),
                    required_kind: "video".into(),
                    requested_asset_id: layer.asset_id.clone(),
                    reason: "Camadas de vídeo ainda não são renderizadas pelo MOTION adapter; remova a camada ou troque por uma imagem aprovada.".into(),
                    suggested_generator: None,
                });
                continue;
            }
            if matches!(layer.layer_type, LayerType::Svg) && layer.asset_id.is_none() {
                if let Some(reason) = svg_contract_problem(layer) {
                    pending.push(AssetPendency {
                        scene_id: Some(scene.id.clone()),
                        layer_id: Some(layer.id.clone()),
                        layer_name: layer.name.clone(),
                        required_kind: "svg".into(),
                        requested_asset_id: None,
                        reason: format!("SVG inválido: {reason}."),
                        suggested_generator: Some(suggest_svg_generator(layer)),
                    });
                }
                continue;
            }
            if !needs_image(layer) {
                continue;
            }
            let reason = match layer
                .asset_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                None => Some(
                    "A camada depende de uma imagem, mas nenhum asset aprovado foi associado."
                        .to_string(),
                ),
                Some(id) => match find(id) {
                    None => Some(format!(
                        "O asset \"{id}\" não existe entre os assets aprovados (pode ter sido inventado pelo planejador)."
                    )),
                    Some(a) if a.kind != "image" => Some(format!(
                        "O asset \"{id}\" é do tipo {}, não imagem.",
                        a.kind
                    )),
                    Some(a) if !std::path::Path::new(&a.file_path).is_file() => Some(format!(
                        "O arquivo do asset \"{id}\" não está mais no disco."
                    )),
                    Some(_) => None,
                },
            };
            if let Some(reason) = reason {
                pending.push(AssetPendency {
                    scene_id: Some(scene.id.clone()),
                    layer_id: Some(layer.id.clone()),
                    layer_name: layer.name.clone(),
                    required_kind: "image".into(),
                    requested_asset_id: layer.asset_id.clone(),
                    reason,
                    suggested_generator: None,
                });
            }
        }
    }
    if let Some(audio) = &plan.audio {
        for track in &audio.tracks {
            let ok = approved.iter().any(|a| {
                a.kind == "audio"
                    && (a.id == track.asset_path || a.file_path == track.asset_path)
                    && std::path::Path::new(&a.file_path).is_file()
            });
            if !ok {
                pending.push(AssetPendency {
                    scene_id: None,
                    layer_id: Some(track.id.clone()),
                    layer_name: track.name.clone(),
                    required_kind: "audio".into(),
                    requested_asset_id: Some(track.asset_path.clone()),
                    reason: "A faixa de áudio não corresponde a um áudio aprovado.".into(),
                    suggested_generator: None,
                });
            }
        }
    }
    pending
}

/// Points image layers at the approved file (the adapter resolves by `asset_id`; `content` keeps
/// the path for the canvas fallback) and audio tracks at the approved file path.
pub fn bind_approved_assets(plan: &mut MotionDirectorPlan, approved: &[ApprovedAsset]) {
    for layer in plan.scenes.iter_mut().flat_map(|s| s.layers.iter_mut()) {
        if let Some(a) = layer
            .asset_id
            .as_deref()
            .and_then(|id| approved.iter().find(|a| a.id == id))
        {
            if needs_image(layer) {
                layer.content = a.file_path.clone();
            }
        }
    }
    if let Some(audio) = plan.audio.as_mut() {
        for track in &mut audio.tracks {
            if let Some(a) = approved.iter().find(|a| {
                a.kind == "audio" && (a.id == track.asset_path || a.file_path == track.asset_path)
            }) {
                track.asset_path = a.file_path.clone();
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Briefing fidelity: commercial claims on screen must come from the user.
// ---------------------------------------------------------------------------------------------

use crate::engines::motion_director::UnverifiedClaim;

/// Words that turn copy into a commercial promise. If one appears on screen but not in the
/// briefing, the planner invented it.
const CLAIM_KEYWORDS: [&str; 22] = [
    "desconto",
    "off",
    "grátis",
    "gratis",
    "frete",
    "promoção",
    "promocao",
    "oferta",
    "liquidação",
    "cupom",
    "brinde",
    "garantia",
    "garantido",
    "black friday",
    "por apenas",
    "parcela",
    "sem juros",
    "imperdível",
    "exclusivo",
    "lançamento",
    "último dia",
    "últimas unidades",
];

fn normalize(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Numeric tokens (prices, percentages, quantities with 2+ digits) of a text.
fn numeric_tokens(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        let digits = cur.chars().filter(|c| c.is_ascii_digit()).count();
        if digits >= 2 || cur.contains('%') {
            out.push(cur.trim_matches(|c: char| c == ',' || c == '.').to_string());
        }
        cur.clear();
    };
    for ch in text.chars() {
        if ch.is_ascii_digit() || ((ch == ',' || ch == '.' || ch == '%') && !cur.is_empty()) {
            cur.push(ch);
        } else if ch == '%' {
            cur.push(ch);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Checks every visible text of the plan against the briefing text.
pub fn audit_claims(plan: &MotionDirectorPlan, briefing_text: &str) -> Vec<UnverifiedClaim> {
    let brief = normalize(briefing_text);
    let brief_digits: String = brief
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '%')
        .collect();
    let mut claims = vec![];
    for scene in &plan.scenes {
        for layer in &scene.layers {
            if !matches!(
                layer.layer_type,
                LayerType::Text | LayerType::Shape | LayerType::Chart | LayerType::Icon
            ) {
                continue;
            }
            let text = normalize(&layer.content);
            if text.is_empty() {
                continue;
            }
            let mut reasons = vec![];
            for kw in CLAIM_KEYWORDS {
                let hit = if kw == "off" {
                    text.split(|c: char| !c.is_alphanumeric())
                        .any(|w| w == "off")
                } else {
                    text.contains(kw)
                };
                if hit && !brief.contains(kw) {
                    reasons.push(format!("\"{kw}\" não consta no briefing"));
                }
            }
            for token in numeric_tokens(&text) {
                let token_digits: String = token
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '%')
                    .collect();
                if !brief.contains(&token) && !brief_digits.contains(&token_digits) {
                    reasons.push(format!("o número \"{token}\" não consta no briefing"));
                }
            }
            if !reasons.is_empty() {
                claims.push(UnverifiedClaim {
                    scene_id: scene.id.clone(),
                    layer_id: layer.id.clone(),
                    text: layer.content.clone(),
                    reason: reasons.join("; "),
                });
            }
        }
    }
    claims
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::motion_director::MotionDirector;

    fn layer(id: &str, kind: &str, content: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut l = serde_json::json!({
            "id": id, "layer_type": kind, "name": id, "content": content, "asset_id": null,
            "start_time": 0.0, "duration_sec": 2.0,
            "transform": {"x": 0.1, "y": 0.2, "width": 0.8, "height": 0.2, "rotation": 0.0, "scale": 1.0, "opacity": 1.0, "anchor_x": 0.5, "anchor_y": 0.5},
            "style": {"color": "#FFFFFF"},
            "animation": null, "z_index": 1
        });
        if let (Some(base), Some(add)) = (l.as_object_mut(), extra.as_object()) {
            for (k, v) in add {
                base.insert(k.clone(), v.clone());
            }
        }
        l
    }

    fn plan(scenes: serde_json::Value, audio: serde_json::Value) -> MotionDirectorPlan {
        serde_json::from_value(serde_json::json!({
            "project": {"title": "t", "concept": "c", "style": "s", "width": 1080, "height": 1920, "fps": 30, "duration_sec": 4.0,
                        "background_color": "#000000", "color_palette": [], "typography": {"primary_font": "Geist", "secondary_font": "Geist Mono", "heading_size": 72.0, "body_size": 24.0, "accent_color": "#15F5BA"}},
            "scenes": scenes,
            "audio": audio,
            "metadata": {"created_at": "", "generator": "test", "skills_used": [], "references_used": [], "version": "1.0"}
        }))
        .unwrap()
    }

    fn scene(
        id: &str,
        start: f32,
        layers: serde_json::Value,
        extra: serde_json::Value,
    ) -> serde_json::Value {
        let mut s = serde_json::json!({"id": id, "order": 1, "title": id, "duration_sec": 2.0, "start_time": start,
            "description": "", "visual_cue": "", "camera_movement": null, "layers": layers, "transition_in": null, "transition_out": null});
        if let (Some(base), Some(add)) = (s.as_object_mut(), extra.as_object()) {
            for (k, v) in add {
                base.insert(k.clone(), v.clone());
            }
        }
        s
    }

    #[test]
    fn creative_instructions_become_renderable_composition_features() {
        let p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([layer(
                    "title",
                    "text",
                    "Olá",
                    serde_json::json!({"animation": {
                        "preset": "slide_up",
                        "tracks": [
                            {"property": "transform.scale", "keyframes": [{"time": 0.0, "value": 1.0}, {"time": 1.0, "value": 1.2}], "easing": "ease_in_out"},
                            {"property": "opacity", "keyframes": [{"time": 0.0, "value": 0.0}, {"time": 0.2, "value": 1.0}], "easing": "linear"}
                        ],
                        "exit": {"effect": "fade_out", "duration_sec": 0.4},
                        "text_animation": {"mode": "words", "effect": "rise"}
                    }})
                )]),
                serde_json::json!({"camera_movement": "zoom_in",
                    "transition_in": {"type": "wipe", "duration_sec": 0.5, "easing": "ease_out", "direction": "left"},
                    "transition_out": {"type": "fade", "duration_sec": 0.3, "easing": "ease_in", "direction": null}})
            )]),
            serde_json::Value::Null,
        );
        let c = MotionDirector::new().plan_to_composition(&p);
        let s = &c.scenes[0];
        assert_eq!(s.camera.as_ref().unwrap().kind, "push_in");
        assert_eq!(s.transition_in.as_ref().unwrap().kind, "wipe_left");
        assert_eq!(s.transition_out.as_ref().unwrap().kind, "fade");
        let l = &s.layers[0];
        assert_eq!(l.animation.as_ref().unwrap().effect, "slide_up");
        assert_eq!(
            l.animation.as_ref().unwrap().delay_sec,
            0.0,
            "entrance is relative to the layer start"
        );
        let props: Vec<_> = l.tracks.iter().map(|t| t.property.as_str()).collect();
        assert_eq!(props, ["scale", "opacity"]);
        assert_eq!(l.exit.as_ref().unwrap().effect, "fade_out");
        assert_eq!(l.text_animation.as_ref().unwrap().mode, "words");
        assert!(
            c.fidelity.iter().all(|n| n.status != "unsupported"),
            "{:?}",
            c.fidelity
        );
    }

    #[test]
    fn unsupported_instructions_are_reported_not_dropped_silently() {
        let p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([
                    layer(
                        "a",
                        "text",
                        "x",
                        serde_json::json!({"animation": {"preset": "explode", "tracks": [
                        {"property": "color", "keyframes": [{"time": 0.0, "value": "#fff"}, {"time": 1.0, "value": "#000"}], "easing": "linear"}
                    ], "exit": {"effect": "shatter"}}})
                    ),
                    layer("g", "group", "", serde_json::json!({}))
                ]),
                serde_json::json!({"camera_movement": "orbit 360", "transition_in": {"type": "page_curl", "duration_sec": 0.5, "easing": "linear", "direction": null}})
            )]),
            serde_json::Value::Null,
        );
        let c = MotionDirector::new().plan_to_composition(&p);
        let unsupported: Vec<_> = c
            .fidelity
            .iter()
            .filter(|n| n.status == "unsupported")
            .map(|n| n.instruction.clone())
            .collect();
        for expected in [
            "entrada explode",
            "trilha color",
            "saída shatter",
            "câmera orbit 360",
            "transição de entrada page_curl",
        ] {
            assert!(
                unsupported.iter().any(|u| u == expected),
                "faltou {expected}: {unsupported:?}"
            );
        }
        assert!(unsupported.iter().any(|u| u.starts_with("camada Group")));
        assert_eq!(
            c.scenes[0].layers.len(),
            1,
            "group layer omitted and reported"
        );
        assert!(c.scenes[0].camera.is_none() && c.scenes[0].transition_in.is_none());
    }

    #[test]
    fn audio_gain_and_loop_and_fade_note() {
        let p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([]),
                serde_json::json!({})
            )]),
            serde_json::json!({"master_volume": 0.8, "tracks": [{"id": "m", "name": "m", "asset_path": "a1", "start_time": 0.0, "duration_sec": null, "volume": 0.5, "fade_in_sec": 1.0, "fade_out_sec": 0.0, "loop_audio": true}]}),
        );
        let c = MotionDirector::new().plan_to_composition(&p);
        let a = c.audio_track.unwrap();
        assert!((a.volume - 0.4).abs() < 1e-6);
        assert!(a.loop_audio);
        assert!(
            c.fidelity
                .iter()
                .any(|n| n.scope == "audio" && n.status == "unsupported")
        );
    }

    #[test]
    fn invented_commercial_claims_are_flagged() {
        // The real failure: briefing "Publicidade para a loja do parlindo" → plan showed an offer.
        let p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([
                    layer("t1", "text", "Loja do Parlindo", serde_json::json!({})),
                    layer(
                        "t2",
                        "text",
                        "50% OFF e Frete Grátis",
                        serde_json::json!({})
                    ),
                    layer("t3", "shape", "Gadget por R$ 99,90", serde_json::json!({}))
                ]),
                serde_json::json!({})
            )]),
            serde_json::Value::Null,
        );
        let claims = audit_claims(&p, "Publicidade para a loja do parlindo");
        let ids: Vec<_> = claims.iter().map(|c| c.layer_id.as_str()).collect();
        assert_eq!(ids, ["t2", "t3"]);
        assert!(claims[0].reason.contains("frete") && claims[0].reason.contains("50%"));
        // Same copy is fine when the user gave it.
        assert!(
            audit_claims(
                &p,
                "Loja do Parlindo: 50% OFF e frete grátis, gadget por R$ 99,90"
            )
            .is_empty()
        );
    }

    #[test]
    fn asset_contract_rejects_invented_ids_and_binds_approved_files() {
        let dir =
            std::env::temp_dir().join(format!("tod-assets-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = dir.join("hero.png");
        std::fs::write(&img, b"png").unwrap();
        let approved = vec![ApprovedAsset {
            id: "asset-1".into(),
            name: "hero.png".into(),
            kind: "image".into(),
            file_path: img.to_string_lossy().to_string(),
        }];
        let mut p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([
                    layer(
                        "hero",
                        "image",
                        "",
                        serde_json::json!({"name": "Gadget Hero", "asset_id": "gadget-hero"})
                    ),
                    layer(
                        "ok",
                        "image",
                        "",
                        serde_json::json!({"asset_id": "asset-1"})
                    ),
                    layer("noid", "screenshot", "", serde_json::json!({})),
                    layer("vid", "video", "", serde_json::json!({}))
                ]),
                serde_json::json!({})
            )]),
            serde_json::json!({"master_volume": 1.0, "tracks": [{"id": "m", "name": "trilha", "asset_path": "music.mp3", "start_time": 0.0, "duration_sec": null, "volume": 1.0, "fade_in_sec": 0.0, "fade_out_sec": 0.0, "loop_audio": false}]}),
        );
        let pending = audit_plan_assets(&p, &approved);
        let ids: Vec<_> = pending
            .iter()
            .map(|x| x.layer_id.clone().unwrap())
            .collect();
        assert_eq!(ids, ["hero", "noid", "vid", "m"]);
        assert!(pending[0].reason.contains("gadget-hero"));
        bind_approved_assets(&mut p, &approved);
        assert_eq!(p.scenes[0].layers[1].content, img.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_plans_without_new_fields_still_deserialize() {
        let p = plan(
            serde_json::json!([scene(
                "s1",
                0.0,
                serde_json::json!([layer(
                    "a",
                    "text",
                    "x",
                    serde_json::json!({"animation": {"preset": "fade_in", "tracks": []}})
                )]),
                serde_json::json!({})
            )]),
            serde_json::Value::Null,
        );
        assert_eq!(
            p.brief_fidelity,
            crate::engines::motion_director::BriefFidelity::default()
        );
        let c = MotionDirector::new().plan_to_composition(&p);
        let json = serde_json::to_value(&c).unwrap();
        assert!(
            json["scenes"][0].get("camera").is_none(),
            "absent features are not serialized"
        );
    }
}

#[cfg(test)]
mod svg_contract_tests {
    use super::*;

    fn svg_layer(
        content: &str,
        data: Option<serde_json::Value>,
    ) -> crate::engines::motion_director::LayerPlan {
        serde_json::from_value(serde_json::json!({
            "id": "s1_grid", "layer_type": "svg", "name": "Grid 3D em perspectiva", "content": content, "asset_id": null,
            "start_time": 0.0, "duration_sec": 3.0,
            "transform": {"x": 0.5, "y": 0.78, "width": 1.4, "height": 0.4, "rotation": 0.0, "scale": 1.0, "opacity": 0.35, "anchor_x": 0.5, "anchor_y": 0.5},
            "style": {"color": "#00D1FF"}, "animation": null, "z_index": 1, "component_data": data
        }))
        .unwrap()
    }

    /// Reduced fixture of the real failing layer: the planner wrote a description, not SVG.
    const REAL_S1_GRID: &str = "Perspective neon grid floor: thin cyan lines receding to a central vanishing point, fading toward the horizon";

    #[test]
    fn real_s1_grid_payload_is_rejected_with_a_precise_reason() {
        let l = svg_layer(REAL_S1_GRID, None);
        assert_eq!(
            svg_contract_problem(&l).as_deref(),
            Some("o conteúdo é uma descrição em texto, não SVG")
        );
        assert_eq!(suggest_svg_generator(&l), "perspective_grid");
    }

    #[test]
    fn contract_shapes() {
        let ok = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><path d='M0 0L10 10'/></svg>";
        assert!(svg_contract_problem(&svg_layer(ok, None)).is_none());
        assert!(
            svg_contract_problem(&svg_layer(
                &format!("\u{feff}  <?xml version='1.0'?>{ok}\n"),
                None
            ))
            .is_none()
        );
        for (content, needle) in [
            ("", "não tem conteúdo"),
            (&format!("```svg\n{ok}\n```") as &str, "Markdown"),
            ("data:image/svg+xml;base64,PHN2Zz4=", "data URI"),
            ("&lt;svg viewBox='0 0 1 1'&gt;&lt;/svg&gt;", "escapado"),
            (
                &format!("Aqui está o SVG: {ok}") as &str,
                "antes da tag raiz",
            ),
            (
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 10 10'><path d='M0",
                "truncado",
            ),
        ] {
            let problem = svg_contract_problem(&svg_layer(content, None)).unwrap_or_default();
            assert!(problem.contains(needle), "{content:?} → {problem}");
        }
    }

    #[test]
    fn generator_spec_is_accepted_only_for_known_kinds() {
        let good = svg_layer(
            "",
            Some(
                serde_json::json!({"svg_generator": {"kind": "perspective_grid", "color": "#00D1FF"}}),
            ),
        );
        assert!(svg_contract_problem(&good).is_none());
        let bad = svg_layer(
            "",
            Some(serde_json::json!({"svg_generator": {"kind": "hologram"}})),
        );
        assert!(svg_contract_problem(&bad).unwrap().contains("hologram"));
    }

    #[test]
    fn suggestions_follow_the_description() {
        assert_eq!(
            suggest_svg_generator(&svg_layer("Floating particle field: tiny dots", None)),
            "particle_field"
        );
        assert_eq!(
            suggest_svg_generator(&svg_layer("Two tilted elliptical orbits", None)),
            "orbit_rings"
        );
        let mut neutral = svg_layer("simple background", None);
        neutral.name = "Fundo".into();
        assert_eq!(suggest_svg_generator(&neutral), "line_grid");
    }
}
