use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosterOptions {
    pub paper: String, // "A4", "A3", "Letter", "Legal", "Personalizado"
    pub custom_w_mm: Option<f64>,
    pub custom_h_mm: Option<f64>,
    pub orientation: String, // "Retrato", "Paisagem"
    pub mode: String,        // "Por páginas", "Por largura"
    pub cols: u32,
    pub width_cm: f64,
    pub margin_mm: f64,
    pub overlap_mm: f64,
    pub crop_marks: bool,
    pub page_numbers: bool,
    pub effect: String, // "Original", "P&B", "HalftoneMono", "HalftoneColor", "FloydSteinberg", "HighContrast"
    pub dot_shape: Option<String>, // "circle", "square"
    pub dot_pitch_mm: Option<f64>, // spacing between dots in mm (e.g. 4.0)
    pub min_dot_size: Option<f64>, // 0.0 to 1.0
    pub max_dot_size: Option<f64>, // 0.0 to 1.0
    pub brightness: Option<f64>, // -100 to 100
    pub contrast: Option<f64>, // -100 to 100
    pub invert: Option<bool>,
    pub intensity: Option<f64>,
    pub dot_color: Option<String>, // hex e.g. "#000000"
    pub bg_color: Option<String>,  // hex e.g. "#ffffff"
    pub rotate_deg: Option<u32>,   // 0, 90, 180, 270
    pub source_path: String,
    pub target_pdf: String,
    #[serde(default)]
    pub sheets_axis: Option<String>, // "Na largura" | "Na altura" | "width" | "height"
    #[serde(default)]
    pub sheets_count: Option<u32>,
    #[serde(default)]
    pub rows: Option<u32>,
    #[serde(default)]
    pub human_height_cm: Option<f64>,
    #[serde(default)]
    pub export_quality: Option<String>, // "lossless" (FlateDecode) | "high" (JPEG 95)
}

impl Default for PosterOptions {
    fn default() -> Self {
        Self {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 4,
            width_cm: 60.0,
            margin_mm: 10.0,
            overlap_mm: 5.0,
            crop_marks: true,
            page_numbers: true,
            effect: "Original".into(),
            dot_shape: None,
            dot_pitch_mm: None,
            min_dot_size: None,
            max_dot_size: None,
            brightness: None,
            contrast: None,
            invert: None,
            intensity: None,
            dot_color: None,
            bg_color: None,
            rotate_deg: None,
            source_path: String::new(),
            target_pdf: String::new(),
            sheets_axis: None,
            sheets_count: None,
            rows: None,
            human_height_cm: None,
            export_quality: Some("lossless".into()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PosterSpec {
    pub paper_w_mm: f64,
    pub paper_h_mm: f64,
    pub useful_w_mm: f64,
    pub useful_h_mm: f64,
    pub total_w_cm: f64,
    pub total_h_cm: f64,
    pub cols: u32,
    pub rows: u32,
    pub pages: u32,
    pub dpi: u32,
    pub low_dpi: bool,
    pub img_w: u32,
    pub img_h: u32,
    pub human_scale_ratio: f64, // (human_height_cm * 10) / (total_h_cm * 10)
    #[serde(default)]
    pub mounted_w_cm: Option<f64>,
    #[serde(default)]
    pub mounted_h_cm: Option<f64>,
    #[serde(default)]
    pub human_height_cm: Option<f64>,
    #[serde(default)]
    pub recommended_res_150_dpi: Option<String>,
    #[serde(default)]
    pub recommended_res_300_dpi: Option<String>,
    #[serde(default)]
    pub dpi_assessment: Option<String>,
}
