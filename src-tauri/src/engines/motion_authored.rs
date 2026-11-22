//! Authored compositions (M18): a producer agent writes a composition specific to the briefing.
//!
//! The agent runs with tools disabled and only returns text (a `toolsondesk-authored@1` JSON
//! package). Nothing it returns is executed here: the package is validated statically, executed
//! first in a disposable headless Chromium under a no-network CSP (critic, determinism, time and
//! memory limits) and only then previewed/rendered. See docs/AUTHORED-COMPOSITION-SECURITY.md.

use crate::engines::agents::{AgentManager, RunRequest};
use crate::engines::motion_director::MotionBriefing;
use crate::engines::motion_fidelity::ApprovedAsset;
use crate::engines::motion_skills;
use crate::error::{AppError, AppResult};
use serde::Serialize;

/// Producer Skills from the managed `@technomanceer/motion-studio-skills@1.1.1` package that teach
/// frame-driven HTML/SVG compositions, with the director Skill used for each kind of video.
pub const PRODUCER_SKILLS: [&str; 3] = ["explainer-motion", "shorts-director", "story-studio"];

pub fn default_producer_for(project_type: &str, aspect_ratio: &str) -> &'static str {
    match project_type {
        "explainer" | "tutorial" | "data" => "explainer-motion",
        "brand" | "story" | "institutional" => "story-studio",
        _ if aspect_ratio == "9:16" => "shorts-director",
        _ => "explainer-motion",
    }
}

/// The contract given to the producer (mirrors scripts/motion_authored.mjs validation).
pub const AUTHORED_CONTRACT: &str = r##"Return ONE JSON object and nothing else:
{"schema":"toolsondesk-authored@1","title":string,"width":int,"height":int,"fps":int,"duration_sec":number,
 "background":"#RRGGBB","styles":CSS,"markup":HTML/SVG placed inside the stage,"script":JavaScript,
 "scenes":[{"id":string,"start":number,"end":number,"purpose":string}],
 "holds":[{"start":number,"end":number,"intentional":true}]  (optional: deliberate empty moments)}
The stage (#stage) is width×height px. The script MUST declare `function onFrame(t, frame) { ... }` that
sets every animated style/attribute as a PURE function of t (seconds); top-level code may build DOM
once (deterministically; write your own seeded PRNG if needed). Helpers: MotionKit.easings
(linear, inQuad, outQuad, inOutQuad, outCubic, inOutCubic, outQuart, outExpo, inOutSine, outBack,
spring), MotionKit.lerp, MotionKit.clamp01, MotionKit.progressAt, MotionKit.createSvgMotion,
MotionKit.stage.
FORBIDDEN (the package is rejected): network APIs, import/require, eval/Function, setTimeout/
setInterval/requestAnimationFrame, Date, performance, Math.random, storage, cookies, navigator,
location, window.open/parent/top, workers, Blob, innerHTML/outerHTML/insertAdjacentHTML,
document.write, addEventListener or on* handlers, <script>/<iframe>/<object>/<foreignObject>/<form>
in markup, @import/@font-face, any http(s) URL (only the SVG/XLink namespace URIs are allowed).
Images: only `asset:ID` of the APPROVED ASSETS below (e.g. <img src="asset:ID">).
Layout: keep all text inside a 6% safe area; give text containers explicit widths so long lines wrap.
Make it a real motion design piece for THIS briefing: layered composition, kinetic typography,
vector elements, masks, parallax/camera, transitions between scenes. Only state facts from the briefing."##;

#[derive(Debug, Clone, Serialize)]
pub struct AuthoredGeneration {
    pub package: serde_json::Value,
    pub producer_skill: String,
    pub skills_used: Vec<String>,
    pub agent_id: String,
    pub model: Option<String>,
}

pub fn build_producer_prompt(
    briefing: &MotionBriefing,
    producer: &str,
    approved: &[ApprovedAsset],
) -> (String, Vec<String>) {
    let mut skills_used = vec![];
    let mut guidance = String::new();
    for name in [producer, "motion-director"] {
        if let Some(g) = motion_skills::skill_guidance(name, 9000) {
            skills_used.push(g.id());
            guidance.push_str(&format!(
                "\n--- MOTION Studio Skill {} (sha256 {}…) ---\n{}\n",
                g.id(),
                &g.sha256[..12],
                g.excerpt
            ));
        }
    }
    let assets = if approved.is_empty() {
        "(none — do not use images)".to_string()
    } else {
        approved
            .iter()
            .filter(|a| a.kind == "image")
            .map(|a| format!("- asset:{} · {}", a.id, a.name))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (w, h) = match briefing.aspect_ratio.as_str() {
        "16:9" => (1920, 1080),
        "1:1" => (1080, 1080),
        "4:5" => (1080, 1350),
        _ => (1080, 1920),
    };
    let prompt = format!(
        "You are the producer of a motion design film (Tools on Desk authored composition).\n{AUTHORED_CONTRACT}\n\nFORMAT: width {w}, height {h}, fps {fps}, duration {dur}s.\n\nBRIEFING (facts you may state; do not invent prices, offers or claims):\n{prompt}\nStyle: {style}\nProject type: {ptype}\n\nAPPROVED ASSETS:\n{assets}\n{guidance}\nReturn only the JSON object.",
        fps = briefing.fps.unwrap_or(30),
        dur = briefing.duration_sec.unwrap_or(15.0),
        prompt = briefing.prompt,
        style = briefing.style,
        ptype = briefing.project_type,
    );
    (prompt, skills_used)
}

/// Extracts the JSON object from the agent answer (accepts ```json fences around it).
pub fn parse_package(text: &str) -> AppResult<serde_json::Value> {
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err(AppError::Creative(
            "[AUTHORED_INVALID] O agente não retornou um pacote JSON.".into(),
        ));
    };
    if b <= a {
        return Err(AppError::Creative(
            "[AUTHORED_INVALID] Resposta sem objeto JSON.".into(),
        ));
    }
    let value: serde_json::Value = serde_json::from_str(&text[a..=b]).map_err(|e| {
        AppError::Creative(format!(
            "[AUTHORED_INVALID] Pacote autoral não é JSON válido: {e}"
        ))
    })?;
    if value.get("schema").and_then(|s| s.as_str()) != Some("toolsondesk-authored@1") {
        return Err(AppError::Creative(
            "[AUTHORED_SCHEMA] O pacote não declara schema toolsondesk-authored@1.".into(),
        ));
    }
    Ok(value)
}

/// Runs the producer agent (consumes the user's plan quota; only on explicit request).
pub async fn generate(
    briefing: &MotionBriefing,
    agent_id: &str,
    producer: &str,
    approved: &[ApprovedAsset],
    run_id: Option<&str>,
) -> AppResult<AuthoredGeneration> {
    if !PRODUCER_SKILLS.contains(&producer) {
        return Err(AppError::InvalidInput(format!(
            "Skill produtora desconhecida: {producer}"
        )));
    }
    if agent_id.is_empty() || agent_id == "nvidia" {
        return Err(AppError::InvalidInput(
            "A composição autoral precisa de um agente local (Claude Code, Codex, Antigravity ou OpenCode).".into(),
        ));
    }
    let (prompt, skills_used) = build_producer_prompt(briefing, producer, approved);
    let req = RunRequest {
        prompt,
        model: briefing.agent_model.clone(),
        system_instruction: None,
        images: vec![],
        timeout: crate::engines::agents::runner::clamp_timeout(Some(600)),
    };
    let text = AgentManager::execute(agent_id, req, run_id, &|_| {}).await?;
    let mut package = parse_package(&text)?;
    package["producer_skill"] = serde_json::Value::String(producer.into());
    Ok(AuthoredGeneration {
        package,
        producer_skill: producer.into(),
        skills_used,
        agent_id: agent_id.into(),
        model: briefing.agent_model.clone(),
    })
}

/// Homologation example (fictional briefing). Generated from examples/authored/*.mjs.
pub const EXAMPLE_PACKAGE: &str =
    include_str!("../../../examples/authored/noite-das-estrelas.authored.json");
pub const EXAMPLE_ASSET_ID: &str = "demo-lua";

/// Procedural "moon through a telescope" picture used by the example (no external download).
pub fn render_example_asset(path: &std::path::Path) -> AppResult<()> {
    let size = 640u32;
    let mut img = image::RgbaImage::new(size, size);
    let c = size as f32 / 2.0;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 - c, y as f32 - c);
        let r = (dx * dx + dy * dy).sqrt() / c;
        let mut px = [10u8, 8, 30, 255];
        if r < 0.82 {
            let shade =
                (0.55 + 0.45 * (1.0 - ((dx + dy * 0.3) / c + 0.4).clamp(0.0, 1.0))).clamp(0.0, 1.0);
            let craters = [
                (0.2f32, -0.25f32, 0.12f32),
                (-0.3, 0.1, 0.17),
                (0.25, 0.35, 0.09),
                (-0.05, -0.45, 0.07),
                (0.45, -0.05, 0.1),
            ];
            let mut v = 200.0 * shade;
            for (cx, cy, cr) in craters {
                let d = ((dx / c - cx).powi(2) + (dy / c - cy).powi(2)).sqrt();
                if d < cr {
                    v *= 0.72 + 0.28 * (d / cr);
                }
            }
            let v = v.clamp(0.0, 255.0) as u8;
            px = [v, v.saturating_sub(6), v.saturating_sub(18), 255];
        } else if r < 0.9 {
            let g = ((0.9 - r) / 0.08 * 90.0) as u8;
            px = [40 + g / 2, 60 + g, 120 + g, 255];
        }
        *p = image::Rgba(px);
    }
    img.save(path)
        .map_err(|e| AppError::Internal(format!("Não foi possível salvar o asset de exemplo: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_parsing_accepts_fences_and_rejects_other_schemas() {
        let ok = "```json\n{\"schema\":\"toolsondesk-authored@1\",\"width\":1080}\n```";
        assert_eq!(parse_package(ok).unwrap()["width"], 1080);
        assert!(parse_package("sem json").is_err());
        assert!(parse_package("{\"schema\":\"outro\"}").is_err());
    }

    #[test]
    fn example_package_is_valid_json_with_the_example_asset() {
        let v: serde_json::Value = serde_json::from_str(EXAMPLE_PACKAGE).unwrap();
        assert_eq!(v["schema"], "toolsondesk-authored@1");
        assert!(
            v["markup"]
                .as_str()
                .unwrap()
                .contains(&format!("asset:{EXAMPLE_ASSET_ID}"))
        );
    }

    #[test]
    fn producer_prompt_contains_contract_briefing_and_only_approved_images() {
        let b: MotionBriefing = serde_json::from_value(serde_json::json!({"prompt": "Feira de ciências (teste)", "project_type": "reels", "style": "Cinematográfico", "aspect_ratio": "9:16", "references": []})).unwrap();
        let approved = vec![
            ApprovedAsset {
                id: "a1".into(),
                name: "foto.png".into(),
                kind: "image".into(),
                file_path: "/x".into(),
            },
            ApprovedAsset {
                id: "m1".into(),
                name: "trilha.mp3".into(),
                kind: "audio".into(),
                file_path: "/y".into(),
            },
        ];
        let (p, _) = build_producer_prompt(&b, "shorts-director", &approved);
        assert!(
            p.contains("function onFrame(t, frame)") && p.contains("Feira de ciências (teste)")
        );
        assert!(p.contains("asset:a1") && !p.contains("asset:m1"));
        assert!(p.contains("width 1080, height 1920"));
        assert_eq!(default_producer_for("reels", "9:16"), "shorts-director");
        assert_eq!(
            default_producer_for("explainer", "16:9"),
            "explainer-motion"
        );
    }

    #[test]
    fn example_asset_renders() {
        let path =
            std::env::temp_dir().join(format!("tod-lua-{}.png", uuid::Uuid::new_v4().simple()));
        render_example_asset(&path).unwrap();
        assert_eq!(image::image_dimensions(&path).unwrap(), (640, 640));
        let _ = std::fs::remove_file(path);
    }
}
