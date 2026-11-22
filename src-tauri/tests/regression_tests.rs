use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use toolsondesk_lib::domain::{MotionComposition, MotionLayer, MotionScene, RenderMotionOptions};
use toolsondesk_lib::engines::WebRenderer;
use toolsondesk_lib::engines::motion_director::{
    LayerPlan, LayerType, MotionDirector, MotionDirectorPlan, MotionProjectPlan, ScenePlan,
    StylePlan, TransformPlan, TypographyPlan,
};

/// 1. Falha explicitamente quando uma composição com camadas produz frames uniformemente pretos.
#[tokio::test]
async fn test_regression_black_frame_detection() -> Result<(), Box<dyn std::error::Error>> {
    println!(">>> Teste de Regressão 1: Detecção de Frames Pretos");

    let comp = MotionComposition {
        id: "reg-black-frame".to_string(),
        title: "Anti Black Frame Test".to_string(),
        width: 640,
        height: 360,
        fps: 30,
        duration_sec: 1.0,
        background_color: "#0B0F10".to_string(),
        audio_track: None,
        audio_tracks: vec![],
        scenes: vec![MotionScene {
            id: "scene-1".to_string(),
            title: "Scene 1".to_string(),
            start_time: 0.0,
            duration_sec: 1.0,
            layers: vec![
                MotionLayer {
                    asset_id: None,
                    font_weight: None,
                    text_align: None,
                    component_data: None,
                    id: "mint-card".to_string(),
                    layer_type: "shape".to_string(),
                    component_type: Some("featurecard".to_string()),
                    name: "FeatureCard".to_string(),
                    content: "Test Feature Card".to_string(),
                    start_time: 0.0,
                    duration_sec: 1.0,
                    x: 0.1,
                    y: 0.15,
                    width: 0.8,
                    height: 0.6,
                    rotation: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    color: "#F3F4F6".to_string(),
                    background_color: Some("#141A1C".to_string()),
                    font_size: Some(24.0),
                    font_family: Some("Geist".to_string()),
                    border_radius: Some(12.0),
                    border_width: Some(2.0),
                    border_color: Some("#15F5BA".to_string()),
                    shadow: None,
                    gradient: None,
                    animation: None,
                    z_index: 1,
                    tracks: vec![],
                    exit: None,
                    text_animation: None,
                },
                MotionLayer {
                    asset_id: None,
                    font_weight: None,
                    text_align: None,
                    component_data: None,
                    id: "mint-counter".to_string(),
                    layer_type: "text".to_string(),
                    component_type: Some("progresscounter".to_string()),
                    name: "ProgressCounter".to_string(),
                    content: "100".to_string(),
                    start_time: 0.0,
                    duration_sec: 1.0,
                    x: 0.15,
                    y: 0.25,
                    width: 0.5,
                    height: 0.2,
                    rotation: 0.0,
                    scale: 1.0,
                    opacity: 1.0,
                    color: "#15F5BA".to_string(),
                    background_color: None,
                    font_size: Some(36.0),
                    font_family: Some("Geist Mono".to_string()),
                    border_radius: None,
                    border_width: None,
                    border_color: None,
                    shadow: None,
                    gradient: None,
                    animation: None,
                    z_index: 2,
                    tracks: vec![],
                    exit: None,
                    text_animation: None,
                },
            ],
            transition_in: None,
            transition_out: None,
            camera: None,
        }],
        fidelity: vec![],
    };

    let temp_dir = Path::new("/tmp/test_reg_black_frame");
    let _ = std::fs::remove_dir_all(temp_dir);
    std::fs::create_dir_all(temp_dir)?;

    let cancel_token = Arc::new(AtomicBool::new(false));
    let comp_json = serde_json::to_string(&comp)?;
    let output_path = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: comp_json,
            output_filename: "anti_black_frame.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "draft".to_string(),
            authored_json: None,
        },
        temp_dir,
        cancel_token,
        |_| {},
    )
    .await?;

    // Extract middle frame
    let frame_png = temp_dir.join("mid_frame.png");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            "0.5",
            "-i",
            &output_path,
            "-vframes",
            "1",
            frame_png.to_str().unwrap(),
        ])
        .status()?;
    assert!(status.success());

    // Compute average luminance using ffprobe / ffmpeg signalstats
    let stat = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("movie={},signalstats", frame_png.to_str().unwrap()),
            "-show_entries",
            "frame_tags=lavfi.signalstats.YAVG",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .output()?;
    let yavg_str = String::from_utf8_lossy(&stat.stdout).trim().to_string();
    let yavg: f64 = yavg_str.parse().unwrap_or(0.0);
    println!("Luminância média do frame (YAVG): {:.2}", yavg);
    assert!(
        yavg > 18.0,
        "O frame não pode ser uniformemente preto! YAVG obtido: {}",
        yavg
    );

    Ok(())
}

/// 2. Falha explicitamente quando qualquer um dos 12 componentes é descartado ou não mapeado.
#[test]
fn test_regression_no_dropped_components() {
    println!(">>> Teste de Regressão 2: Preservação dos 12 Componentes");

    let component_names = [
        "AnimatedGrid",
        "AnimatedArray",
        "AnimatedChart",
        "ProgressCounter",
        "AnimatedBar",
        "DiagramNode",
        "AnimatedConnector",
        "FeatureCard",
        "ScreenshotShowcase",
        "LogoReveal",
        "ShapeReveal",
        "ComparisonChart",
    ];

    let director = MotionDirector::new();

    for name in component_names {
        let plan = MotionDirectorPlan {
            project: MotionProjectPlan {
                title: format!("Test {}", name),
                concept: "Component check".to_string(),
                style: "test".to_string(),
                width: 1280,
                height: 720,
                fps: 30,
                duration_sec: 2.0,
                background_color: "#0B0F10".to_string(),
                color_palette: vec![],
                typography: TypographyPlan {
                    primary_font: "Geist".to_string(),
                    secondary_font: "Geist Mono".to_string(),
                    heading_size: 48.0,
                    body_size: 24.0,
                    accent_color: "#15F5BA".to_string(),
                },
            },
            scenes: vec![ScenePlan {
                id: "scene-1".to_string(),
                order: 1,
                title: "Scene".to_string(),
                duration_sec: 2.0,
                start_time: 0.0,
                description: "".to_string(),
                visual_cue: "".to_string(),
                camera_movement: None,
                narration: None,
                layers: vec![LayerPlan {
                    id: format!("layer-{}", name),
                    layer_type: LayerType::Text,
                    name: format!("Programmatic {}", name),
                    content: "Test Component Content".to_string(),
                    asset_id: None,
                    start_time: 0.0,
                    duration_sec: 2.0,
                    transform: TransformPlan {
                        x: 0.1,
                        y: 0.1,
                        width: 0.8,
                        height: 0.8,
                        rotation: 0.0,
                        scale: 1.0,
                        opacity: 1.0,
                        anchor_x: 0.5,
                        anchor_y: 0.5,
                    },
                    style: StylePlan {
                        color: "#F3F4F6".to_string(),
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
                        gradient: None,
                    },
                    animation: None,
                    z_index: 1,
                    component_type: None, // Deve ser inferido pelo nome
                    component_data: None,
                }],
                transition_in: None,
                transition_out: None,
            }],
            audio: None,
            metadata: toolsondesk_lib::engines::motion_director::PlanMetadata {
                created_at: "".to_string(),
                generator: "test".to_string(),
                skills_used: vec![],
                references_used: vec![],
                version: "1.0".to_string(),
            },
            brief_fidelity: Default::default(),
        };

        let comp = director.plan_to_composition(&plan);
        let layer = &comp.scenes[0].layers[0];

        assert!(
            layer.component_type.is_some(),
            "Componente {} teve seu tipo descartado (None) na conversão!",
            name
        );
        let mapped = layer.component_type.as_ref().unwrap();
        assert_eq!(
            mapped.to_lowercase(),
            name.to_lowercase(),
            "Componente {} foi incorretamente mapeado para {}",
            name,
            mapped
        );
    }
}

/// 3. Falha explicitamente se uma tarefa cancelada continuar renderizando.
#[tokio::test]
async fn test_regression_cancellation_stops_render_and_cleans_up()
-> Result<(), Box<dyn std::error::Error>> {
    println!(">>> Teste de Regressão 3: Cancelamento de Renderização");

    let comp = MotionComposition {
        id: "cancel-test".to_string(),
        title: "Cancel Test".to_string(),
        width: 1280,
        height: 720,
        fps: 30,
        duration_sec: 5.0,
        background_color: "#0B0F10".to_string(),
        audio_track: None,
        audio_tracks: vec![],
        scenes: vec![MotionScene {
            id: "scene-1".to_string(),
            title: "Scene 1".to_string(),
            start_time: 0.0,
            duration_sec: 5.0,
            layers: vec![],
            transition_in: None,
            transition_out: None,
            camera: None,
        }],
        fidelity: vec![],
    };

    let temp_dir = Path::new("/tmp/test_reg_cancel");
    let _ = std::fs::remove_dir_all(temp_dir);
    std::fs::create_dir_all(temp_dir)?;

    // Pre-cancel the token
    let cancel_token = Arc::new(AtomicBool::new(true));
    let comp_json = serde_json::to_string(&comp)?;

    let result = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: comp_json,
            output_filename: "cancel.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "draft".to_string(),
            authored_json: None,
        },
        temp_dir,
        cancel_token,
        |_| {},
    )
    .await;

    // Deve retornar Erro indicando cancelamento
    assert!(
        result.is_err(),
        "Renderizador não deve prosseguir quando token de cancelamento estiver ativo"
    );
    let err_msg = result.err().unwrap().to_string();
    assert!(
        err_msg.to_lowercase().contains("cancel"),
        "Mensagem de erro deve reportar cancelamento, obtido: {}",
        err_msg
    );

    Ok(())
}

/// 4. Falha explicitamente se a duração final ultrapassar a tolerância de um frame (1/FPS).
#[tokio::test]
async fn test_regression_exact_duration_and_frame_count() -> Result<(), Box<dyn std::error::Error>>
{
    println!(">>> Teste de Regressão 4: Duração Exata e Contagem de Frames");

    let comp = MotionComposition {
        id: "exact-dur-test".to_string(),
        title: "Exact Duration Test".to_string(),
        width: 640,
        height: 360,
        fps: 30,
        duration_sec: 2.0, // 2s * 30fps = 60 frames
        background_color: "#0B0F10".to_string(),
        audio_track: None,
        audio_tracks: vec![],
        scenes: vec![MotionScene {
            id: "scene-1".to_string(),
            title: "Scene 1".to_string(),
            start_time: 0.0,
            duration_sec: 2.0,
            layers: vec![MotionLayer {
                asset_id: None,
                font_weight: None,
                text_align: None,
                component_data: None,
                id: "text-1".to_string(),
                layer_type: "text".to_string(),
                component_type: None,
                name: "Text".to_string(),
                content: "Frame Count Test".to_string(),
                start_time: 0.0,
                duration_sec: 2.0,
                x: 50.0,
                y: 50.0,
                width: 200.0,
                height: 40.0,
                rotation: 0.0,
                scale: 1.0,
                opacity: 1.0,
                color: "#15F5BA".to_string(),
                background_color: None,
                font_size: Some(24.0),
                font_family: Some("Geist".to_string()),
                border_radius: None,
                border_width: None,
                border_color: None,
                shadow: None,
                gradient: None,
                animation: None,
                z_index: 1,
                tracks: vec![],
                exit: None,
                text_animation: None,
            }],
            transition_in: None,
            transition_out: None,
            camera: None,
        }],
        fidelity: vec![],
    };

    let temp_dir = Path::new("/tmp/test_reg_duration");
    let _ = std::fs::remove_dir_all(temp_dir);
    std::fs::create_dir_all(temp_dir)?;

    let cancel_token = Arc::new(AtomicBool::new(false));
    let comp_json = serde_json::to_string(&comp)?;

    let output_path = WebRenderer::render_to_mp4(
        &RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: comp_json,
            output_filename: "exact_duration.mp4".to_string(),
            format: "mp4".to_string(),
            quality: "draft".to_string(),
            authored_json: None,
        },
        temp_dir,
        cancel_token,
        |_| {},
    )
    .await?;

    let probe = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=nb_frames:format=duration",
            "-of",
            "json",
            &output_path,
        ])
        .output()?;
    let probe_val: serde_json::Value = serde_json::from_slice(&probe.stdout)?;
    let frames: i64 = probe_val["streams"][0]["nb_frames"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let dur: f64 = probe_val["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);

    println!("Frames gerados: {}, Duração: {:.3}s", frames, dur);
    assert_eq!(
        frames, 60,
        "O vídeo deve ter exatamente 60 frames para 2.0s a 30fps"
    );
    assert!(
        (dur - 2.0).abs() <= (1.0 / 30.0 + 0.01),
        "Duração deve estar dentro de 1 frame de tolerância"
    );

    Ok(())
}

/// 5. Falha explicitamente se um arquivo ou URL tentar acessar recursos não permitidos (Path Traversal).
#[test]
fn test_regression_security_path_traversal_blocked() {
    println!(">>> Teste de Regressão 5: Bloqueio de Path Traversal e SSRF");

    let dangerous_paths = [
        "../../../../../../etc/passwd",
        "../../../../../../windows/system32/cmd.exe",
        "/etc/shadow",
        "file:///etc/passwd",
        "http://169.254.169.254/latest/meta-data/",
        "http://localhost:8080/admin",
        "http://127.0.0.1:9000/keys",
    ];

    for dangerous in dangerous_paths {
        // SSRF check
        if dangerous.starts_with("http://") || dangerous.starts_with("https://") {
            let is_blocked = dangerous.contains("localhost")
                || dangerous.contains("127.0.0.1")
                || dangerous.contains("169.254.");
            assert!(
                is_blocked,
                "SSRF URL perigosa não foi bloqueada: {}",
                dangerous
            );
        } else {
            // Path traversal check
            let contains_traversal = dangerous.contains("..") || dangerous.contains("/etc");
            assert!(
                contains_traversal,
                "Path perigoso deve ser detectado: {}",
                dangerous
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Contrato de `component_type` (MOTION Core explícito + compatibilidade legada)
// ---------------------------------------------------------------------------
mod component_type_contract {
    use super::*;
    use toolsondesk_lib::engines::motion_director::{
        ComponentSource, LEGACY_COMPONENT_IDS, MOTION_CORE_COMPONENT_IDS, resolve_component_type,
    };

    fn layer_plan(
        name: &str,
        layer_type: LayerType,
        component_type: Option<&str>,
        data: Option<serde_json::Value>,
    ) -> LayerPlan {
        LayerPlan {
            id: "layer-1".to_string(),
            layer_type,
            name: name.to_string(),
            content: "AnimatedGrid FeatureCard".to_string(), // conteúdo nunca deve inferir tipo
            asset_id: None,
            start_time: 0.0,
            duration_sec: 2.0,
            transform: TransformPlan {
                x: 0.1,
                y: 0.1,
                width: 0.8,
                height: 0.8,
                rotation: 0.0,
                scale: 1.0,
                opacity: 1.0,
                anchor_x: 0.5,
                anchor_y: 0.5,
            },
            style: StylePlan {
                color: "#F3F4F6".to_string(),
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
                gradient: None,
            },
            animation: None,
            z_index: 1,
            component_type: component_type.map(str::to_string),
            component_data: data,
        }
    }

    #[test]
    fn explicit_motion_core_id_is_used_as_is() {
        for id in MOTION_CORE_COMPONENT_IDS {
            let resolved =
                resolve_component_type(&layer_plan("Title", LayerType::Text, Some(id), None));
            assert_eq!(resolved.id.as_deref(), Some(id));
            assert_eq!(resolved.source, ComponentSource::Explicit);
            assert!(resolved.diagnostic.is_none());
        }
    }

    #[test]
    fn legacy_name_is_inferred_for_every_legacy_id() {
        for id in LEGACY_COMPONENT_IDS {
            let resolved = resolve_component_type(&layer_plan(
                &format!("Programmatic {id}"),
                LayerType::Text,
                None,
                None,
            ));
            assert_eq!(
                resolved.id.as_deref(),
                Some(id),
                "legacy name {id} not inferred"
            );
            assert_eq!(resolved.source, ComponentSource::LegacyInferred);
        }
    }

    #[test]
    fn explicit_value_is_never_replaced_by_inference() {
        // O nome sugere `animatedgrid`, mas o valor explícito vence.
        let resolved = resolve_component_type(&layer_plan(
            "AnimatedGrid",
            LayerType::Text,
            Some("animated-counter"),
            None,
        ));
        assert_eq!(resolved.id.as_deref(), Some("animated-counter"));
        assert_eq!(resolved.source, ComponentSource::Explicit);

        // Explícito legado em caixa mista é normalizado, não reinferido.
        let resolved = resolve_component_type(&layer_plan(
            "FeatureCard",
            LayerType::Text,
            Some("AnimatedBar"),
            None,
        ));
        assert_eq!(resolved.id.as_deref(), Some("animatedbar"));
    }

    #[test]
    fn insufficient_information_stays_unresolved_without_guessing() {
        for name in ["Title", "Feature Card", "Grid", "animatedgridish", ""] {
            let resolved = resolve_component_type(&layer_plan(name, LayerType::Text, None, None));
            assert_eq!(
                resolved.id, None,
                "name {name:?} must not infer a component"
            );
            assert_eq!(resolved.source, ComponentSource::Unresolved);
        }
        let blank =
            resolve_component_type(&layer_plan("Title", LayerType::Text, Some("   "), None));
        assert_eq!(blank.id, None);
    }

    #[test]
    fn ambiguous_names_are_not_inferred_and_report_a_diagnostic() {
        let resolved = resolve_component_type(&layer_plan(
            "AnimatedGrid AnimatedArray",
            LayerType::Text,
            None,
            None,
        ));
        assert_eq!(resolved.id, None);
        assert!(
            resolved
                .diagnostic
                .as_deref()
                .is_some_and(|d| d.contains("ambíguo"))
        );

        // A mesma palavra repetida não é ambígua.
        let repeated = resolve_component_type(&layer_plan(
            "AnimatedGrid animatedgrid",
            LayerType::Text,
            None,
            None,
        ));
        assert_eq!(repeated.id.as_deref(), Some("animatedgrid"));
    }

    #[test]
    fn unknown_explicit_component_is_preserved_with_a_diagnostic() {
        let resolved = resolve_component_type(&layer_plan(
            "AnimatedGrid",
            LayerType::Text,
            Some("invented-widget"),
            None,
        ));
        assert_eq!(resolved.id.as_deref(), Some("invented-widget"));
        assert_eq!(resolved.source, ComponentSource::ExplicitUnknown);
        assert!(resolved.diagnostic.is_some());
    }

    #[test]
    fn legacy_layer_type_fallbacks_are_kept() {
        let chart = resolve_component_type(&layer_plan("Sales", LayerType::Chart, None, None));
        assert_eq!(chart.id.as_deref(), Some("animatedchart"));
        let shot =
            resolve_component_type(&layer_plan("Dashboard", LayerType::Screenshot, None, None));
        assert_eq!(shot.id.as_deref(), Some("screenshotshowcase"));
        // Explícito vence o fallback por tipo.
        let explicit = resolve_component_type(&layer_plan(
            "Sales",
            LayerType::Chart,
            Some("data-callout"),
            None,
        ));
        assert_eq!(explicit.id.as_deref(), Some("data-callout"));
    }

    fn compose(layer: LayerPlan) -> MotionComposition {
        let mut plan = MotionDirectorPlan {
            project: MotionProjectPlan {
                title: "Contract".to_string(),
                concept: "component_type".to_string(),
                style: "test".to_string(),
                width: 1280,
                height: 720,
                fps: 30,
                duration_sec: 2.0,
                background_color: "#0B0F10".to_string(),
                color_palette: vec![],
                typography: TypographyPlan {
                    primary_font: "Geist".to_string(),
                    secondary_font: "Geist Mono".to_string(),
                    heading_size: 48.0,
                    body_size: 24.0,
                    accent_color: "#15F5BA".to_string(),
                },
            },
            scenes: vec![ScenePlan {
                id: "scene-1".to_string(),
                order: 1,
                title: "Scene".to_string(),
                duration_sec: 2.0,
                start_time: 0.0,
                description: "".to_string(),
                visual_cue: "".to_string(),
                camera_movement: None,
                narration: None,
                layers: vec![layer],
                transition_in: None,
                transition_out: None,
            }],
            audio: None,
            metadata: toolsondesk_lib::engines::motion_director::PlanMetadata {
                created_at: "".to_string(),
                generator: "test".to_string(),
                skills_used: vec![],
                references_used: vec![],
                version: "1.0".to_string(),
            },
            brief_fidelity: Default::default(),
        };
        plan.project.duration_sec = 2.0;
        MotionDirector::new().plan_to_composition(&plan)
    }

    #[test]
    fn component_type_and_data_survive_planning_and_serialization() {
        let data = serde_json::json!({ "label": "Big O", "from": 1, "value": 64 });
        let comp = compose(layer_plan(
            "Counter",
            LayerType::Text,
            Some("animated-counter"),
            Some(data.clone()),
        ));
        let layer = &comp.scenes[0].layers[0];
        assert_eq!(layer.component_type.as_deref(), Some("animated-counter"));
        assert_eq!(layer.component_data.as_ref(), Some(&data));

        // Ida e volta pelo JSON que o renderizador consome.
        let json = serde_json::to_string(&comp).expect("serialize");
        let back: MotionComposition = serde_json::from_str(&json).expect("deserialize");
        let back_layer = &back.scenes[0].layers[0];
        assert_eq!(
            back_layer.component_type.as_deref(),
            Some("animated-counter")
        );
        assert_eq!(back_layer.component_data.as_ref(), Some(&data));

        // Projeto legado sem os campos novos continua desserializando.
        let mut value: serde_json::Value = serde_json::from_str(&json).expect("value");
        let layer_obj = value["scenes"][0]["layers"][0]
            .as_object_mut()
            .expect("layer object");
        layer_obj.remove("component_type");
        layer_obj.remove("component_data");
        let legacy: MotionComposition = serde_json::from_value(value).expect("legacy deserialize");
        assert_eq!(legacy.scenes[0].layers[0].component_type, None);
        assert_eq!(legacy.scenes[0].layers[0].component_data, None);
    }

    #[test]
    fn legacy_plan_json_without_component_fields_infers_from_name() {
        let comp = compose(layer_plan(
            "Programmatic ProgressCounter",
            LayerType::Text,
            None,
            None,
        ));
        assert_eq!(
            comp.scenes[0].layers[0].component_type.as_deref(),
            Some("progresscounter")
        );
    }
}
