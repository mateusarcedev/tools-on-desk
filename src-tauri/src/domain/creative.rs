//! Legacy data models for SQLite database compatibility and user data preservation.
//!
//! ToolsOnDesk does not generate creative assets or execute AI agents, but existing
//! user databases and historical migrations must remain valid without schema changes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeProject {
    pub id: String,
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
    pub output_path: Option<String>,
    pub thumbnail_path: Option<String>,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreativeAsset {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub asset_type: String,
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
    pub modality: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub parameters_json: Option<String>,
    pub output_path: Option<String>,
    pub duration_ms: u64,
    pub status: String,
    pub error: Option<String>,
    pub created_at: String,
}
