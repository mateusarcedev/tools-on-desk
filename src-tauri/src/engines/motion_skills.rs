//! Real MOTION Studio Skills from the managed runtime (M16).
//!
//! The app-managed runtime pins `@technomanceer/motion-studio-skills@1.1.1`, which ships the
//! first-party `motion-director` Skill with a SHA-256 per file in `public-skills.json`. The planner
//! uses the director's storyboard and asset rules from that exact, verified snapshot instead of a
//! paraphrase. If the package is missing or the digest does not match, nothing is injected and the
//! plan records that the Skill was not used (no silent substitution).

use crate::platform::PathManager;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const SKILLS_PACKAGE: &str = "@technomanceer/motion-studio-skills";

#[derive(Debug, Clone, PartialEq)]
pub struct SkillGuidance {
    pub name: String,
    pub version: String,
    pub sha256: String,
    pub excerpt: String,
}

impl SkillGuidance {
    /// Identifier recorded in `metadata.skills_used`.
    pub fn id(&self) -> String {
        format!("{SKILLS_PACKAGE}/{}@{}", self.name, self.version)
    }

    pub fn prompt_block(&self) -> String {
        format!(
            "\nMOTION STUDIO SKILL (verified {} sha256:{}…) — follow these rules:\n{}\n",
            self.id(),
            &self.sha256[..12],
            self.excerpt
        )
    }
}

pub fn skills_root() -> PathBuf {
    PathManager::motion_runtime_dir()
        .join("node_modules")
        .join("@technomanceer")
        .join("motion-studio-skills")
}

/// Text between two `## ` headings (start inclusive, end exclusive).
pub fn section(markdown: &str, start: &str, end: &str) -> Option<String> {
    let a = markdown.find(start)?;
    let rest = &markdown[a..];
    let b = rest[start.len()..]
        .find(end)
        .map(|i| i + start.len())
        .unwrap_or(rest.len());
    Some(rest[..b].trim().to_string())
}

/// Loads a Skill and verifies its digest against the package manifest.
pub fn load_verified(root: &Path, name: &str) -> Option<(String, String, String)> {
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("public-skills.json")).ok()?)
            .ok()?;
    let entry = manifest["skills"]
        .as_array()?
        .iter()
        .find(|s| s["name"] == name)?;
    let rel = entry["path"].as_str()?;
    if rel.contains("..") || Path::new(rel).is_absolute() {
        return None;
    }
    let bytes = std::fs::read(root.join(rel)).ok()?;
    let digest = hex::encode(Sha256::digest(&bytes));
    if digest != entry["sha256"].as_str()? {
        return None;
    }
    let version = entry["version"].as_str().unwrap_or("unknown").to_string();
    Some((String::from_utf8(bytes).ok()?, version, digest))
}

pub fn director_guidance_from(root: &Path) -> Option<SkillGuidance> {
    let (text, version, sha256) = load_verified(root, "motion-director")?;
    let asset_rule = text
        .lines()
        .find(|l| l.contains("ask for missing essential assets"))
        .map(|l| l.trim().to_string())
        .unwrap_or_default();
    let storyboard = section(&text, "## Stage 3", "\n## Stage 4")?;
    Some(SkillGuidance {
        name: "motion-director".into(),
        version,
        sha256,
        excerpt: format!("{asset_rule}\n\n{storyboard}"),
    })
}

/// Whole verified Skill text (truncated), for producer prompts.
pub fn skill_guidance_from(root: &Path, name: &str, max_chars: usize) -> Option<SkillGuidance> {
    let (text, version, sha256) = load_verified(root, name)?;
    let excerpt: String = text.chars().take(max_chars).collect();
    Some(SkillGuidance {
        name: name.into(),
        version,
        sha256,
        excerpt,
    })
}

pub fn skill_guidance(name: &str, max_chars: usize) -> Option<SkillGuidance> {
    skill_guidance_from(&skills_root(), name, max_chars)
}

pub fn director_guidance() -> Option<SkillGuidance> {
    director_guidance_from(&skills_root())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(skill_text: &str, declared_sha: Option<&str>) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("tod-skills-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(root.join("skills/motion-director")).unwrap();
        std::fs::write(root.join("skills/motion-director/SKILL.md"), skill_text).unwrap();
        let sha = declared_sha
            .map(str::to_string)
            .unwrap_or_else(|| hex::encode(Sha256::digest(skill_text.as_bytes())));
        let manifest = serde_json::json!({"skills": [{"name": "motion-director", "path": "skills/motion-director/SKILL.md", "version": "snapshot-test", "sha256": sha}]});
        std::fs::write(root.join("public-skills.json"), manifest.to_string()).unwrap();
        root
    }

    const SKILL: &str = "# MD\n6. **Source** — The agent must inspect what exists and **ask for missing essential assets** rather than invent them.\n## Stage 3 · STORYBOARD\nVary scale per scene.\n## Stage 4 · ANIMATOR\nnot included";

    #[test]
    fn verified_skill_excerpt_contains_asset_rule_and_storyboard_only() {
        let g = director_guidance_from(&fixture(SKILL, None)).unwrap();
        assert!(g.excerpt.contains("ask for missing essential assets"));
        assert!(g.excerpt.contains("Vary scale per scene."));
        assert!(!g.excerpt.contains("not included"));
        assert_eq!(
            g.id(),
            "@technomanceer/motion-studio-skills/motion-director@snapshot-test"
        );
    }

    #[test]
    fn tampered_skill_is_not_used() {
        assert!(director_guidance_from(&fixture(SKILL, Some("00ff"))).is_none());
    }

    #[test]
    fn missing_package_yields_none() {
        assert!(director_guidance_from(Path::new("/nonexistent/skills")).is_none());
    }

    /// Real managed runtime, when installed on this machine.
    #[test]
    fn real_runtime_skill_verifies_when_present() {
        let root = skills_root();
        if !root.join("public-skills.json").is_file() {
            return;
        }
        let g = director_guidance().expect("motion-director deve verificar com o sha256 do pacote");
        assert!(g.excerpt.contains("STORYBOARD"));
    }
}
