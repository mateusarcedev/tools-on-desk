#[cfg(test)]
mod tests {
    use crate::domain::{
        AudioConvertOptions, AudioTrimOptions, ErrorLogEntry, ErrorLogFilter, PdfCompressOptions,
        PdfMergeOptions, PdfOrganizeOptions, PdfPageAction, PdfSplitOptions, PdfToDocxOptions,
        PosterOptions, Task, TaskStatus, VideoExtractFrameOptions, VideoTrimOptions,
    };
    use crate::engines::{
        AudioEngine, DocumentEngine, DownloadEngine, ExternalToolManager, ImageEngine, MediaEngine,
        PosterEngine, VideoEngine,
    };
    use crate::storage::Db;
    use crate::utils::clipboard::copy_text_to_system_clipboard;
    use image::{Rgb, RgbImage};
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn test_sqlite_tasks_and_history() {
        let db = Db::new_in_memory().expect("Falha ao criar banco em memória");

        let task = Task {
            id: "test-task-1".into(),
            name: "teste.png".into(),
            op: "Converter".into(),
            mod_name: "images".into(),
            status: TaskStatus::Waiting,
            progress: 0.0,
            source_path: Some("/tmp/teste.png".into()),
            target_path: Some("/tmp/teste.jpg".into()),
            options_json: None,
            error: None,
            size_mb: Some(1.2),
            speed: None,
            created_at: "hoje".into(),
            finished_at: None,
        };

        db.insert_task(&task).expect("Falha ao inserir tarefa");

        let fetched = db.get_task("test-task-1").expect("Falha ao buscar tarefa");
        assert!(fetched.is_some());
        let t = fetched.unwrap();
        assert_eq!(t.status, TaskStatus::Waiting);

        db.update_task_status("test-task-1", TaskStatus::Processing, 0.5, None, None)
            .expect("Falha ao atualizar status");

        let updated = db.get_task("test-task-1").unwrap().unwrap();
        assert_eq!(updated.status, TaskStatus::Processing);
        assert_eq!(updated.progress, 0.5);

        let list = db.list_tasks().expect("Falha ao listar tarefas");
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn test_poster_engine_calculation_and_pdf() {
        let temp_dir = std::env::temp_dir().join("arce_test_poster");
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("test_poster_input.png");
        let pdf_path = temp_dir.join("test_poster_output.pdf");

        // Generate a 1000x800 gradient image
        let mut img = RgbImage::new(1000, 800);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let r = (x % 256) as u8;
            let g = (y % 256) as u8;
            let b = ((x + y) % 256) as u8;
            *pixel = Rgb([r, g, b]);
        }
        img.save(&img_path).unwrap();

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 2,
            width_cm: 60.0,
            margin_mm: 10.0,
            overlap_mm: 5.0,
            crop_marks: true,
            page_numbers: true,
            effect: "Original".into(),
            dot_shape: Some("circle".into()),
            dot_pitch_mm: Some(4.0),
            min_dot_size: Some(0.05),
            max_dot_size: Some(0.95),
            brightness: Some(0.0),
            contrast: Some(0.0),
            invert: Some(false),
            intensity: Some(1.0),
            dot_color: Some("#000000".into()),
            bg_color: Some("#ffffff".into()),
            rotate_deg: Some(0),
            source_path: img_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Falha ao calcular spec");
        assert_eq!(spec.cols, 2);
        assert!(spec.rows >= 1);
        assert!(spec.pages >= 2);
        assert!(spec.dpi > 0);

        let out = PosterEngine::generate_pdf(&options, |_| {}).expect("Falha ao gerar PDF");
        assert!(std::path::Path::new(&out).exists());
        let meta = std::fs::metadata(&out).unwrap();
        assert!(meta.len() > 1000);

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_mandatory_rasterbator_example_4x3_12_sheets() {
        let temp_dir = std::env::temp_dir().join(format!(
            "arce_test_rasterbator_mandatory_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("input_3000x3300.png");
        let pdf_path = temp_dir.join("output_4x3_12sheets.pdf");

        // 3000 x 3300 px test image
        let mut img = RgbImage::new(100, 110);
        for pixel in img.pixels_mut() {
            *pixel = Rgb([128, 128, 128]);
        }
        img.save(&img_path).unwrap();

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 4,
            width_cm: 74.5,
            margin_mm: 10.0,
            overlap_mm: 5.0,
            crop_marks: true,
            page_numbers: true,
            effect: "HalftoneMono".into(),
            dot_shape: Some("circle".into()),
            dot_pitch_mm: Some(6.0),
            min_dot_size: Some(0.1),
            max_dot_size: Some(0.9),
            brightness: Some(0.0),
            contrast: Some(0.0),
            invert: Some(false),
            intensity: Some(1.0),
            dot_color: Some("#0f172a".into()),
            bg_color: Some("#ffffff".into()),
            rotate_deg: Some(0),
            source_path: img_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Cálculo do spec falhou");
        assert_eq!(spec.cols, 4);
        assert_eq!(spec.rows, 3);
        assert_eq!(spec.pages, 12);
        assert_eq!(spec.total_w_cm, 74.5);
        assert!((spec.total_h_cm - 82.0).abs() < 0.2);
        assert!((spec.human_scale_ratio - 2.19).abs() < 0.1);

        let out = PosterEngine::generate_pdf(&options, |_| {}).expect("Falha ao gerar PDF 4x3");
        assert!(std::path::Path::new(&out).exists());
        let meta = std::fs::metadata(&out).unwrap();
        assert!(meta.len() > 1000);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_image_engine_conversion() {
        let temp_dir = std::env::temp_dir().join("arce_test_images");
        std::fs::create_dir_all(&temp_dir).unwrap();

        let src = temp_dir.join("source.png");
        let dst = temp_dir.join("dest.jpg");

        let mut img = RgbImage::new(400, 300);
        for pixel in img.pixels_mut() {
            *pixel = Rgb([255, 0, 0]);
        }
        img.save(&src).unwrap();

        let res = ImageEngine::convert_single(
            src.to_str().unwrap(),
            dst.to_str().unwrap(),
            "jpg",
            85,
            Some(200),
            Some(150),
            false,
        );
        assert!(res.is_ok());
        assert!(dst.exists());

        let out_img = image::open(&dst).unwrap();
        assert_eq!(out_img.width(), 200);
        assert_eq!(out_img.height(), 150);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_download_url_validation_and_ssrf() {
        // Valid public URLs
        assert!(
            DownloadEngine::validate_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_ok()
        );
        assert!(DownloadEngine::validate_url("https://instagram.com/reel/C123456").is_ok());
        assert!(DownloadEngine::validate_url("https://vm.tiktok.com/ZM12345/").is_ok());
        assert!(DownloadEngine::validate_url("https://soundcloud.com/artist/track").is_ok());

        // Injection attacks
        assert!(DownloadEngine::validate_url("https://youtube.com/watch?v=1; rm -rf /").is_err());
        assert!(
            DownloadEngine::validate_url("https://youtube.com/watch?v=1 && echo pwned").is_err()
        );
        assert!(DownloadEngine::validate_url("https://youtube.com/watch?v=1 | whoami").is_err());
        assert!(DownloadEngine::validate_url("https://youtube.com/watch?v=1`whoami`").is_err());

        // SSRF attacks (Localhost, private networks, cloud metadata)
        assert!(DownloadEngine::validate_url("http://localhost:8080/secret").is_err());
        assert!(DownloadEngine::validate_url("http://127.0.0.1:3000").is_err());
        assert!(DownloadEngine::validate_url("http://0.0.0.0:80").is_err());
        assert!(DownloadEngine::validate_url("http://10.0.0.1/admin").is_err());
        assert!(DownloadEngine::validate_url("http://192.168.1.1/router").is_err());
        assert!(DownloadEngine::validate_url("http://172.16.0.5/api").is_err());
        assert!(DownloadEngine::validate_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(DownloadEngine::validate_url("file:///etc/passwd").is_err());
        assert!(DownloadEngine::validate_url("ftp://server.com").is_err());
    }

    #[tokio::test]
    async fn test_external_tools_discovery() {
        let status = ExternalToolManager::check_all_tools().await;
        #[cfg(windows)]
        {
            assert!(
                status.ffmpeg.available,
                "FFmpeg deve estar instalado no Windows de desenvolvimento"
            );
            assert!(
                status.ffprobe.available,
                "ffprobe deve estar instalado no Windows de desenvolvimento"
            );
            assert!(
                status.yt_dlp.available,
                "yt-dlp deve estar instalado no Windows de desenvolvimento"
            );

            let ffmpeg_ver = status.ffmpeg.version.as_deref().unwrap_or("");
            assert!(
                ffmpeg_ver.contains("8.")
                    || ffmpeg_ver.contains("7.")
                    || ffmpeg_ver.contains("ffmpeg")
            );
            assert!(
                status
                    .yt_dlp
                    .version
                    .as_deref()
                    .unwrap_or("")
                    .contains("202")
            );
        }
        #[cfg(not(windows))]
        {
            assert_eq!(status.ffmpeg.name, "ffmpeg");
            assert_eq!(status.ffprobe.name, "ffprobe");
            assert_eq!(status.yt_dlp.name, "yt-dlp");
        }
    }

    #[tokio::test]
    async fn test_synthetic_audio_conversion_and_probe() {
        let temp_dir = std::env::temp_dir().join("arce_test_audio");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let synthetic_wav = temp_dir.join("synthetic.wav");

        let mut gen_cmd = tokio::process::Command::new("ffmpeg");
        gen_cmd.args(&[
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:duration=1",
            synthetic_wav.to_str().unwrap(),
        ]);
        #[cfg(windows)]
        {
            gen_cmd.creation_flags(0x08000000);
        }
        let gen_status = gen_cmd.status().await;
        if gen_status.is_err() || !gen_status.unwrap().success() {
            return;
        }

        assert!(synthetic_wav.exists());

        // Probe media
        let probe_res = MediaEngine::probe(synthetic_wav.to_str().unwrap()).await;
        assert!(probe_res.is_ok());
        let info = probe_res.unwrap();
        assert_eq!(info.audio_streams.len(), 1);
        assert!((info.duration_seconds - 1.0).abs() < 0.2);

        // Test audio conversion
        let cancel = Arc::new(AtomicBool::new(false));
        let convert_opts = AudioConvertOptions {
            input_path: synthetic_wav.to_str().unwrap().into(),
            output_dir: Some(temp_dir.to_str().unwrap().into()),
            format: "mp3".into(),
            bitrate_kbps: Some(192),
            channels: Some(2),
            sample_rate: None,
            normalize_volume: false,
        };
        let conv_res = AudioEngine::convert(&convert_opts, cancel.clone(), |_| {}).await;
        assert!(conv_res.is_ok());
        let mp3_path = conv_res.unwrap();
        assert!(std::path::Path::new(&mp3_path).exists());

        // Test audio trim
        let trim_opts = AudioTrimOptions {
            input_path: mp3_path,
            output_dir: Some(temp_dir.to_str().unwrap().into()),
            start_seconds: 0.1,
            end_seconds: 0.6,
            format: Some("mp3".into()),
        };
        let trim_res = AudioEngine::trim(&trim_opts, cancel, |_| {}).await;
        assert!(trim_res.is_ok());

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_synthetic_video_operations() {
        let temp_dir = std::env::temp_dir().join("arce_test_video");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let synthetic_mp4 = temp_dir.join("synthetic.mp4");

        let mut gen_cmd = tokio::process::Command::new("ffmpeg");
        gen_cmd.args(&[
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=2:size=320x240:rate=30",
            synthetic_mp4.to_str().unwrap(),
        ]);
        #[cfg(windows)]
        {
            gen_cmd.creation_flags(0x08000000);
        }
        let gen_status = gen_cmd.status().await;
        if gen_status.is_err() || !gen_status.unwrap().success() {
            return;
        }

        assert!(synthetic_mp4.exists());

        // Probe video
        let probe_res = MediaEngine::probe(synthetic_mp4.to_str().unwrap()).await;
        assert!(probe_res.is_ok());
        let info = probe_res.unwrap();
        assert_eq!(info.video_streams.len(), 1);
        assert_eq!(info.video_streams[0].width, 320);
        assert_eq!(info.video_streams[0].height, 240);

        // Test trim
        let cancel = Arc::new(AtomicBool::new(false));
        let trim_opts = VideoTrimOptions {
            input_path: synthetic_mp4.to_str().unwrap().into(),
            output_dir: Some(temp_dir.to_str().unwrap().into()),
            start_seconds: 0.5,
            end_seconds: 1.5,
            fast_copy: false,
        };
        let trim_res = VideoEngine::trim(&trim_opts, cancel, |_| {}).await;
        assert!(trim_res.is_ok());

        // Test frame extraction
        let frame_opts = VideoExtractFrameOptions {
            input_path: synthetic_mp4.to_str().unwrap().into(),
            output_dir: Some(temp_dir.to_str().unwrap().into()),
            timestamp_seconds: 0.5,
            format: "jpg".into(),
        };
        let frame_res = VideoEngine::extract_frame(&frame_opts).await;
        assert!(frame_res.is_ok());
        let frame_path = frame_res.unwrap();
        assert!(std::path::Path::new(&frame_path).exists());

        // Clean up
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    // ==========================================
    // MISSÃO 03 TESTS: CENTRAL DE ERROS & DOCUMENT ENGINE
    // ==========================================

    #[test]
    fn test_error_logs_persistence_and_queries() {
        let db = Db::new_in_memory().expect("Falha ao criar banco");

        let err1 = ErrorLogEntry {
            id: "ERR-001".into(),
            created_at: "2026-10-27T10:00:00Z".into(),
            severity: "CRITICAL".into(),
            source: "RUST".into(),
            module: "Documentos".into(),
            operation: "PDF para Word".into(),
            task_id: Some("task-doc-1".into()),
            error_code: "LIBREOFFICE_NOT_FOUND".into(),
            user_message: "LibreOffice não instalado".into(),
            technical_details: Some("Executable soffice not found in PATH or Registry".into()),
            sanitized_stack: None,
            status: "UNRESOLVED".into(),
            app_version: "0.1.0".into(),
            resolved_at: None,
        };

        let err2 = ErrorLogEntry {
            id: "ERR-002".into(),
            created_at: "2026-10-27T11:00:00Z".into(),
            severity: "ERROR".into(),
            source: "TASK".into(),
            module: "Downloads".into(),
            operation: "Download de Vídeo".into(),
            task_id: Some("task-dl-2".into()),
            error_code: "SSRF_SECURITY_BLOCK".into(),
            user_message: "Bloqueio de segurança SSRF".into(),
            technical_details: Some(
                "URL aponta para C:\\Users\\john_doe\\password=secret123".into(),
            ),
            sanitized_stack: None,
            status: "UNRESOLVED".into(),
            app_version: "0.1.0".into(),
            resolved_at: None,
        };

        let err3 = ErrorLogEntry {
            id: "ERR-003".into(),
            created_at: "2026-10-27T12:00:00Z".into(),
            severity: "WARNING".into(),
            source: "TASK".into(),
            module: "Áudio".into(),
            operation: "Conversão de Áudio".into(),
            task_id: None,
            error_code: "BITRATE_FALLBACK".into(),
            user_message: "Taxa de bits reajustada".into(),
            technical_details: None,
            sanitized_stack: None,
            status: "UNRESOLVED".into(),
            app_version: "0.1.0".into(),
            resolved_at: None,
        };

        db.insert_error_log(&err1).unwrap();
        db.insert_error_log(&err2).unwrap();
        db.insert_error_log(&err3).unwrap();

        // 1. Stats
        let stats = db.get_error_stats().unwrap();
        assert_eq!(stats.total, 3);
        assert_eq!(stats.critical, 1);
        assert_eq!(stats.unresolved, 3);

        // 2. Filter by module
        let doc_logs = db
            .get_error_logs(&ErrorLogFilter {
                module: Some("Documentos".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(doc_logs.len(), 1);
        assert_eq!(doc_logs[0].id, "ERR-001");

        // 3. Filter by severity
        let crit_logs = db
            .get_error_logs(&ErrorLogFilter {
                severity: Some("CRITICAL".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(crit_logs.len(), 1);
        assert_eq!(crit_logs[0].error_code, "LIBREOFFICE_NOT_FOUND");

        // 4. Search text
        let search_logs = db
            .get_error_logs(&ErrorLogFilter {
                search: Some("SSRF".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(search_logs.len(), 1);
        assert_eq!(search_logs[0].id, "ERR-002");

        // 5. Verify sanitization on insert (password and user path masked)
        let fetched_err2 = db.get_error_log_by_id("ERR-002").unwrap().unwrap();
        let tech = fetched_err2.technical_details.unwrap();
        assert!(
            !tech.contains("secret123"),
            "Senha não deve estar presente no log"
        );
        assert!(
            !tech.contains("john_doe"),
            "Nome de usuário privado deve estar mascarado"
        );
        assert!(tech.contains("password=[REDACTED]"));
        assert!(tech.contains("C:\\Users\\[USER]\\"));

        // 6. Resolve error
        db.resolve_error_log("ERR-001", true).unwrap();
        let stats_after = db.get_error_stats().unwrap();
        assert_eq!(stats_after.unresolved, 2);

        // 7. Get error by task ID
        let task_err = db.get_error_log_by_task_id("task-dl-2").unwrap().unwrap();
        assert_eq!(task_err.id, "ERR-002");

        // 8. Clear error logs
        let deleted = db.clear_error_logs(None).unwrap();
        assert_eq!(deleted, 3);
        let stats_empty = db.get_error_stats().unwrap();
        assert_eq!(stats_empty.total, 0);
    }

    fn create_synthetic_test_pdf(path: &std::path::Path, page_count: usize) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut page_ids = Vec::new();

        let mut font_dict = lopdf::Dictionary::new();
        font_dict.set("Type", "Font");
        font_dict.set("Subtype", "Type1");
        font_dict.set("BaseFont", "Helvetica");
        let font_id = doc.add_object(font_dict);

        let mut fonts_dict = lopdf::Dictionary::new();
        fonts_dict.set("F1", font_id);

        let mut res_dict = lopdf::Dictionary::new();
        res_dict.set("Font", fonts_dict);
        let res_id = doc.add_object(res_dict);

        for i in 1..=page_count {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 16.into()]),
                    Operation::new("Td", vec![100.into(), 700.into()]),
                    Operation::new(
                        "Tj",
                        vec![Object::string_literal(format!(
                            "Pagina {} - Arce Tools Documento de Teste",
                            i
                        ))],
                    ),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(
                lopdf::Dictionary::new(),
                content.encode().unwrap(),
            ));

            let mut page_dict = lopdf::Dictionary::new();
            page_dict.set("Type", "Page");
            page_dict.set("Parent", pages_id);
            page_dict.set("Contents", content_id);
            page_dict.set("Resources", res_id);
            page_dict.set("MediaBox", vec![0.into(), 0.into(), 595.into(), 842.into()]);
            let page_id = doc.add_object(page_dict);
            page_ids.push(page_id.into());
        }

        let mut pages_dict = lopdf::Dictionary::new();
        pages_dict.set("Type", "Pages");
        pages_dict.set("Kids", page_ids);
        pages_dict.set("Count", page_count as i64);
        doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

        let mut catalog_dict = lopdf::Dictionary::new();
        catalog_dict.set("Type", "Catalog");
        catalog_dict.set("Pages", pages_id);
        let catalog_id = doc.add_object(catalog_dict);

        doc.trailer.set("Root", catalog_id);
        doc.save(path).unwrap();
    }

    #[test]
    fn test_document_engine_pdf_operations() {
        let temp_dir = std::env::temp_dir().join("arce_test_documents");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let pdf1_path = temp_dir.join("test_doc1.pdf");
        let pdf2_path = temp_dir.join("test_doc2.pdf");
        let merged_path = temp_dir.join("merged_output.pdf");

        create_synthetic_test_pdf(&pdf1_path, 3);
        create_synthetic_test_pdf(&pdf2_path, 2);

        // 1. Inspect PDF
        let info = DocumentEngine::inspect_pdf(&pdf1_path).expect("Falha ao inspecionar PDF");
        assert_eq!(info.page_count, 3);
        assert!(!info.is_encrypted);
        assert!(info.file_size_bytes > 0);
        assert_eq!(info.pages.len(), 3);

        // 2. Split PDF by range
        let split_opts = PdfSplitOptions {
            source_path: pdf1_path.to_str().unwrap().into(),
            target_dir: temp_dir.to_str().unwrap().into(),
            mode: "ranges".into(),
            ranges: Some("1-2".into()),
            every_n: None,
            export_single: Some(true),
            output_filename: Some("split_1_2.pdf".into()),
        };
        let split_files = DocumentEngine::split_pdf(&split_opts).expect("Falha ao dividir PDF");
        assert_eq!(split_files.len(), 1);
        let split_info = DocumentEngine::inspect_pdf(&split_files[0]).unwrap();
        assert_eq!(split_info.page_count, 2);

        // 3. Merge PDFs
        let merge_opts = PdfMergeOptions {
            source_paths: vec![
                pdf1_path.to_str().unwrap().into(),
                pdf2_path.to_str().unwrap().into(),
            ],
            target_path: merged_path.to_str().unwrap().into(),
        };
        let merge_res = DocumentEngine::merge_pdfs(&merge_opts).expect("Falha ao unir PDFs");
        assert!(merge_res.success);
        assert_eq!(merge_res.page_count, Some(5)); // 3 + 2 = 5 pages
        assert!(merged_path.exists());

        // 4. Organize PDF (reorder and rotate)
        let organize_output = temp_dir.join("organized.pdf");
        let org_opts = PdfOrganizeOptions {
            source_path: pdf1_path.to_str().unwrap().into(),
            target_path: organize_output.to_str().unwrap().into(),
            pages: vec![
                PdfPageAction {
                    original_page: 2,
                    rotation_deg: 0,
                },
                PdfPageAction {
                    original_page: 1,
                    rotation_deg: 90,
                },
            ],
        };
        let org_res = DocumentEngine::organize_pdf(&org_opts).expect("Falha ao organizar PDF");
        assert_eq!(org_res.page_count, Some(2));
        assert!(organize_output.exists());

        // 5. Compress PDF
        let compressed_output = temp_dir.join("compressed.pdf");
        let comp_opts = PdfCompressOptions {
            source_path: merged_path.to_str().unwrap().into(),
            target_path: compressed_output.to_str().unwrap().into(),
            level: "lossless".into(),
        };
        let comp_res = DocumentEngine::compress_pdf(&comp_opts).expect("Falha ao comprimir PDF");
        assert!(comp_res.success);
        assert!(compressed_output.exists());

        // 6. PDF to DOCX text extraction
        let docx_output = temp_dir.join("extracted_text.docx");
        let docx_opts = PdfToDocxOptions {
            source_path: pdf1_path.to_str().unwrap().into(),
            target_path: Some(docx_output.to_str().unwrap().into()),
            mode: "editable_text".into(),
        };
        let docx_res = DocumentEngine::convert_pdf_to_docx(&docx_opts)
            .expect("Falha na conversão PDF para DOCX");
        assert!(docx_res.success);
        assert!(docx_output.exists());
        assert!(std::fs::metadata(&docx_output).unwrap().len() > 100);

        // 7. Check LibreOffice Status
        let lo_status = DocumentEngine::check_libreoffice();
        // Just verify it doesn't crash and returns a valid notes message
        assert!(!lo_status.notes.is_empty());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_clipboard_copy() {
        let text = "ARCE TOOLS — Teste de Cópia da Área de Transferência";
        let res = copy_text_to_system_clipboard(text);
        // On headless CI / virtual desktop without display server, clipboard may return Ok or Err, but function must not panic
        let _ = res;
    }

    #[test]
    fn test_managed_binaries_directory_and_write_permission() {
        let dir = crate::engines::DependencyManager::get_managed_binaries_dir();
        assert!(dir.exists());
        let has_perm = crate::engines::DependencyManager::check_directory_write_permission(&dir);
        assert!(has_perm);
    }

    #[test]
    fn test_first_run_status_lifecycle() {
        let db = Db::new_in_memory().unwrap();

        // 1. Initial state (first run)
        let initial = crate::engines::DependencyManager::get_first_run_status(&db).unwrap();
        assert!(initial.is_first_run);
        assert!(!initial.completed);
        assert!(!initial.dismissed);

        // 2. Complete setup
        crate::engines::DependencyManager::set_first_run_status(&db, "completed").unwrap();
        let completed = crate::engines::DependencyManager::get_first_run_status(&db).unwrap();
        assert!(!completed.is_first_run);
        assert!(completed.completed);
        assert!(!completed.dismissed);

        // 3. Dismiss setup
        crate::engines::DependencyManager::set_first_run_status(&db, "dismissed").unwrap();
        let dismissed = crate::engines::DependencyManager::get_first_run_status(&db).unwrap();
        assert!(!dismissed.is_first_run);
        assert!(!dismissed.completed);
        assert!(dismissed.dismissed);
    }

    #[test]
    fn test_zip_slip_security_prevention() {
        use std::io::Write;
        let temp_dir = std::env::temp_dir().join("arce_test_zip_slip");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let zip_file_path = temp_dir.join("malicious.zip");
        let file = std::fs::File::create(&zip_file_path).unwrap();
        let mut zip_writer = zip::ZipWriter::new(file);

        // Intentionally create an entry with directory traversal attempt
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip_writer
            .start_file("../../evil_slip.exe", options)
            .unwrap();
        zip_writer.write_all(b"malicious payload").unwrap();
        zip_writer.finish().unwrap();

        let extract_target = temp_dir.join("extract_out");
        std::fs::create_dir_all(&extract_target).unwrap();

        // Must reject extraction due to path traversal
        let result = crate::engines::managed_archive::extract_archive(
            &zip_file_path,
            crate::engines::managed_archive::ArchiveFormat::Zip,
            &extract_target,
            0,
            None,
            1 << 20,
        );
        assert!(result.is_err());
        let err_str = result.err().unwrap().to_string();
        assert!(err_str.contains("inseguros"), "{err_str}");
        assert!(!temp_dir.join("evil_slip.exe").exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_extract_valid_ffmpeg_and_ffprobe_zip() {
        use std::io::Write;
        let temp_dir = std::env::temp_dir().join("arce_test_valid_zip");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let zip_file_path = temp_dir.join("valid_ffmpeg.zip");
        let file = std::fs::File::create(&zip_file_path).unwrap();
        let mut zip_writer = zip::ZipWriter::new(file);

        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        // Add dummy ffmpeg and ffprobe inside subfolder (standard ffmpeg release structure)
        let ffmpeg_name = if cfg!(windows) {
            "ffmpeg-7.1/bin/ffmpeg.exe"
        } else {
            "ffmpeg-7.1/bin/ffmpeg"
        };
        let ffprobe_name = if cfg!(windows) {
            "ffmpeg-7.1/bin/ffprobe.exe"
        } else {
            "ffmpeg-7.1/bin/ffprobe"
        };

        zip_writer.start_file(ffmpeg_name, options).unwrap();
        zip_writer.write_all(b"dummy ffmpeg binary").unwrap();

        zip_writer.start_file(ffprobe_name, options).unwrap();
        zip_writer.write_all(b"dummy ffprobe binary").unwrap();

        zip_writer.finish().unwrap();

        let extract_target = temp_dir.join("extract_out");
        std::fs::create_dir_all(&extract_target).unwrap();

        let keep = |relative: &std::path::Path| -> Option<std::path::PathBuf> {
            relative
                .file_name()
                .map(std::path::PathBuf::from)
                .filter(|name| name.to_string_lossy().starts_with("ff"))
        };
        let count = crate::engines::managed_archive::extract_archive(
            &zip_file_path,
            crate::engines::managed_archive::ArchiveFormat::Zip,
            &extract_target,
            1,
            Some(&keep),
            1 << 20,
        )
        .unwrap();
        assert_eq!(count, 2);
        assert!(
            extract_target
                .join(std::path::Path::new(ffmpeg_name).file_name().unwrap())
                .is_file()
        );
        assert!(
            extract_target
                .join(std::path::Path::new(ffprobe_name).file_name().unwrap())
                .is_file()
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_inspect_tool_with_missing_binary() {
        let info = crate::engines::DependencyManager::inspect_tool(
            "unknown_binary_xyz_123",
            "Teste",
            "Desc",
            "test",
        )
        .await;

        assert_eq!(info.status, crate::domain::DependencyStatus::NotInstalled);
        assert!(info.can_install);
        assert!(!info.is_managed);
    }

    #[test]
    fn test_creative_skills_catalog_and_export() {
        let mgr = crate::engines::SkillManager::new();
        let all_skills = mgr.list_skills(None, None);
        assert_eq!(all_skills.len(), 16);

        // Verify categories
        let design_skills = mgr.list_skills(Some("design"), None);
        assert_eq!(design_skills.len(), 4);

        let motion_skills = mgr.list_skills(Some("motion"), None);
        assert_eq!(motion_skills.len(), 4);

        let video_skills = mgr.list_skills(Some("video"), None);
        assert_eq!(video_skills.len(), 4);

        let quality_skills = mgr.list_skills(Some("3d_quality"), None);
        assert_eq!(quality_skills.len(), 4);

        // Test export to disk
        let temp_dir =
            std::env::temp_dir().join(format!("arce_test_skills_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        mgr.export_skills_to_disk(&temp_dir).unwrap();

        let art_dir_file = temp_dir
            .join("skills")
            .join("art-direction")
            .join("SKILL.md");
        assert!(art_dir_file.is_file());
        let content = std::fs::read_to_string(&art_dir_file).unwrap();
        assert!(content.contains("name: art-direction"));
        assert!(content.contains("Direção de Arte"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_creative_projects_and_assets_sqlite() {
        let db = Db::new_in_memory().unwrap();

        let project = crate::domain::CreativeProject {
            id: "proj-1".into(),
            title: "Anúncio Relâmpago".into(),
            project_type: "motion".into(),
            aspect_ratio: "9:16".into(),
            width: 1080,
            height: 1920,
            fps: 30,
            duration_sec: 15.0,
            prompt: Some("Promoção com preço animado".into()),
            style: Some("Publicitário".into()),
            model: Some("nvidia/llama-3.1-nemotron-70b-instruct".into()),
            skills_used: vec!["kinetic-typography".into(), "motion-transitions".into()],
            data_json: "{}".into(),
            output_path: None,
            thumbnail_path: None,
            status: "draft".into(),
            created_at: "2026-10-28T00:00:00Z".into(),
            updated_at: "2026-10-28T00:00:00Z".into(),
        };

        db.insert_creative_project(&project).unwrap();

        let fetched = db.get_creative_project("proj-1").unwrap();
        assert!(fetched.is_some());
        let p = fetched.unwrap();
        assert_eq!(p.title, "Anúncio Relâmpago");
        assert_eq!(p.skills_used.len(), 2);

        // Asset insertion
        let asset = crate::domain::CreativeAsset {
            id: "asset-1".into(),
            project_id: Some("proj-1".into()),
            name: "logo.png".into(),
            asset_type: "image".into(),
            file_path: "/tmp/logo.png".into(),
            file_size_bytes: 1024,
            width: Some(512),
            height: Some(512),
            duration_sec: None,
            mime_type: Some("image/png".into()),
            created_at: "2026-10-28T00:00:00Z".into(),
        };

        db.insert_creative_asset(&asset).unwrap();
        let assets = db.list_creative_assets(Some("proj-1")).unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].name, "logo.png");
    }

    #[tokio::test]
    async fn test_motion_engine_synthetic_mp4_render() {
        let temp_dir =
            std::env::temp_dir().join(format!("arce_test_motion_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let composition_json = r##"{
            "id": "synthetic-test",
            "title": "Synthetic Test",
            "width": 640,
            "height": 360,
            "fps": 30,
            "duration_sec": 1.0,
            "background_color": "#0B0F10",
            "scenes": [
                {
                    "id": "s1",
                    "title": "Scene 1",
                    "start_time": 0.0,
                    "duration_sec": 1.0,
                    "layers": [
                        {
                            "id": "l1",
                            "layer_type": "text",
                            "name": "Title",
                            "content": "TEST MOTION",
                            "start_time": 0.0,
                            "duration_sec": 1.0,
                            "x": 0.2,
                            "y": 0.4,
                            "width": 0.6,
                            "height": 0.2,
                            "opacity": 1.0,
                            "scale": 1.0,
                            "rotation": 0.0,
                            "color": "#15F5BA",
                            "font_size": 36.0,
                            "animation": null,
                            "z_index": 1
                        }
                    ]
                }
            ],
            "audio_track": null
        }"##;

        let options = crate::domain::RenderMotionOptions {
            project_id: None,
            composition_json: composition_json.into(),
            source_json: None,
            output_filename: "motion_test.mp4".into(),
            format: "mp4".into(),
            quality: "standard".into(),
            authored_json: None,
        };

        let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let rendered_path =
            crate::engines::MotionEngine::render_to_mp4(&options, &temp_dir, cancel_token, |_| {})
                .await;

        if let Ok(path) = rendered_path {
            let p = std::path::Path::new(&path);
            assert!(p.is_file());
            assert!(std::fs::metadata(p).unwrap().len() > 0);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_path_manager_structure() {
        let root = crate::utils::PathManager::app_root_dir();
        assert!(root.to_string_lossy().contains("ToolsOnDesk"));

        let db_file = crate::utils::PathManager::database_file();
        assert!(db_file.to_string_lossy().ends_with("toolsondesk.db"));

        let bin_dir = crate::utils::PathManager::binaries_dir();
        assert!(bin_dir.to_string_lossy().ends_with("binaries"));

        let vault_file = crate::utils::PathManager::vault_file();
        #[cfg(target_os = "windows")]
        assert!(vault_file.to_string_lossy().ends_with(".vault_dpapi.enc"));
        #[cfg(not(target_os = "windows"))]
        assert!(vault_file.to_string_lossy().ends_with(".vault_secure.enc"));
    }

    #[test]
    fn test_migration_manager_idempotence_and_preservation() {
        let temp_dir = std::env::temp_dir().join(format!(
            "toolsondesk_test_migration_{}",
            uuid::Uuid::new_v4()
        ));
        let legacy_dir = temp_dir.join("legacy_app_data");
        let target_dir = temp_dir.join("target_app_data");
        std::fs::create_dir_all(&legacy_dir).unwrap();
        std::fs::create_dir_all(&target_dir).unwrap();

        let legacy_db_file = legacy_dir.join("arce_tools.db");
        let target_db_file = target_dir.join("toolsondesk.db");

        // 1. Create populated legacy database
        let legacy_db = crate::storage::Db::new(&legacy_db_file).unwrap();
        let project = crate::domain::CreativeProject {
            id: "proj-legacy-1".into(),
            title: "Vídeo Promocional Legado".into(),
            project_type: "motion".into(),
            aspect_ratio: "16:9".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            duration_sec: 5.0,
            prompt: Some("Criar logo animado".into()),
            style: Some("Publicitário".into()),
            model: Some("Llama 3.3".into()),
            skills_used: vec!["logo-animation".into()],
            data_json: "{}".into(),
            output_path: Some(
                "C:\\Users\\User\\AppData\\Local\\ArceTools\\workspace\\out.mp4".into(),
            ),
            thumbnail_path: None,
            status: "completed".into(),
            created_at: "2026-10-28T12:00:00Z".into(),
            updated_at: "2026-10-28T12:00:00Z".into(),
        };
        legacy_db.insert_creative_project(&project).unwrap();

        let asset = crate::domain::CreativeAsset {
            id: "asset-legacy-1".into(),
            project_id: Some("proj-legacy-1".into()),
            name: "logo.png".into(),
            asset_type: "image".into(),
            file_path: "C:\\Users\\User\\AppData\\Local\\ArceTools\\workspace\\logo.png".into(),
            file_size_bytes: 4096,
            width: Some(512),
            height: Some(512),
            duration_sec: None,
            mime_type: Some("image/png".into()),
            created_at: "2026-10-28T12:00:00Z".into(),
        };
        legacy_db.insert_creative_asset(&asset).unwrap();

        legacy_db.set_preference("user_theme", "dark").unwrap();

        // 2. Perform direct cross-database copy with backup simulation
        let backup_file = target_dir.join("arce_tools_backup.db");
        {
            let src_conn = rusqlite::Connection::open(&legacy_db_file).unwrap();
            let mut dst_conn = rusqlite::Connection::open(&backup_file).unwrap();
            let backup = rusqlite::backup::Backup::new(&src_conn, &mut dst_conn).unwrap();
            backup
                .run_to_completion(100, std::time::Duration::from_millis(10), None)
                .unwrap();
        }

        let target_db = crate::storage::Db::new(&target_db_file).unwrap();
        {
            let target_conn = rusqlite::Connection::open(&target_db_file).unwrap();
            target_conn
                .execute_batch(&format!(
                    "ATTACH DATABASE '{}' AS legacy;",
                    backup_file.to_string_lossy().replace('\\', "/")
                ))
                .unwrap();

            target_conn.execute("INSERT OR IGNORE INTO creative_projects SELECT * FROM legacy.creative_projects;", []).unwrap();
            target_conn
                .execute(
                    "INSERT OR IGNORE INTO creative_assets SELECT * FROM legacy.creative_assets;",
                    [],
                )
                .unwrap();
            target_conn
                .execute(
                    "INSERT OR IGNORE INTO preferences SELECT * FROM legacy.preferences;",
                    [],
                )
                .unwrap();
            target_conn
                .execute_batch("DETACH DATABASE legacy;")
                .unwrap();
        }

        // 3. Verify data preservation
        let projects = target_db.list_creative_projects(None).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].title, "Vídeo Promocional Legado");

        let assets = target_db.list_creative_assets(None).unwrap();
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].name, "logo.png");

        let theme_pref = target_db.get_preference("user_theme").unwrap();
        assert_eq!(theme_pref, Some("dark".to_string()));

        // 4. Test idempotence: executing again does not duplicate or fail
        {
            let target_conn = rusqlite::Connection::open(&target_db_file).unwrap();
            target_conn
                .execute_batch(&format!(
                    "ATTACH DATABASE '{}' AS legacy;",
                    backup_file.to_string_lossy().replace('\\', "/")
                ))
                .unwrap();
            target_conn.execute("INSERT OR IGNORE INTO creative_projects SELECT * FROM legacy.creative_projects;", []).unwrap();
            target_conn
                .execute_batch("DETACH DATABASE legacy;")
                .unwrap();
        }

        let projects_after = target_db.list_creative_projects(None).unwrap();
        assert_eq!(
            projects_after.len(),
            1,
            "Idempotência violada: registros duplicados"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_platform_system_diagnostics() {
        let os_info = crate::platform::PlatformSystem::get_os_info();
        assert!(
            !os_info.formatted_version.is_empty(),
            "OS version não deve ser vazio"
        );
        assert!(!os_info.arch.is_empty(), "Arch não deve ser vazio");

        let wv_info = crate::platform::PlatformSystem::get_webview_info();
        assert!(
            !wv_info.backend.is_empty(),
            "WebView backend não deve ser vazio"
        );

        let temp_dir = std::env::temp_dir();
        let has_perm = crate::platform::PlatformSystem::check_directory_write_permission(&temp_dir);
        assert!(has_perm, "Diretório temp deve permitir escrita");

        let space_mb = crate::platform::PlatformSystem::get_available_disk_space_mb(&temp_dir);
        assert!(
            space_mb > 0,
            "Espaço livre em disco deve ser maior que 0 MB"
        );
    }

    #[test]
    fn test_process_manager_command_configuration() {
        let mut std_cmd = std::process::Command::new("echo");
        crate::platform::ProcessManager::configure_std_command(&mut std_cmd);

        let mut tokio_cmd = tokio::process::Command::new("echo");
        crate::platform::ProcessManager::configure_command(&mut tokio_cmd);
    }

    #[test]
    fn test_credential_store_key_masking() {
        let raw_key = "nvapi-1234567890abcdef1234567890abcdef1234567890";
        let masked = crate::platform::credentials::CredentialStore::mask_key(raw_key);
        assert!(masked.contains("••••••••"));
        assert!(masked.starts_with("nvapi-"));
        assert!(masked.ends_with("7890"));

        let short_key = "abc";
        assert_eq!(
            crate::platform::credentials::CredentialStore::mask_key(short_key),
            "••••••••"
        );
    }

    #[test]
    fn test_credential_store_zeroize_memory() {
        let mut sensitive = b"SuperSecretPassword123".to_vec();
        crate::platform::credentials::CredentialStore::zeroize_bytes(&mut sensitive);
        for b in sensitive {
            assert_eq!(b, 0, "Buffer de memória deve ser completamente zerado");
        }
    }

    #[test]
    fn test_credential_store_sanitization_avoids_leakage() {
        let secret = "nvapi-super-confidential-token-999";
        let raw_log =
            "Command failed: status 1, stderr='Invalid token nvapi-super-confidential-token-999'"
                .to_string();
        let sanitized = crate::platform::credentials::CredentialStore::sanitize_secret_in_message(
            &raw_log, secret,
        );
        assert!(
            !sanitized.contains(secret),
            "Segredo jamais deve vazar nos logs/mensagens"
        );
        assert!(sanitized.contains("[PROTECTED_KEY]"));
    }

    #[test]
    fn test_credential_store_linux_keyring_present() {
        use crate::platform::credentials::{CredentialStore, test_helpers};
        let _lock = test_helpers::TEST_LOCK.lock().unwrap();
        test_helpers::set_test_mode(1); // Present

        let temp_dir =
            std::env::temp_dir().join(format!("tod_present_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let store_res =
            CredentialStore::store_secret(&temp_dir, "nvidia_api_key", "nvapi-secret-ok-123");
        assert!(
            store_res.is_ok(),
            "Keyring presente deve salvar com sucesso"
        );

        let read_res = CredentialStore::get_secret(&temp_dir, "nvidia_api_key");
        assert_eq!(read_res.unwrap(), Some("nvapi-secret-ok-123".to_string()));

        let del_res = CredentialStore::delete_secret(&temp_dir, "nvidia_api_key");
        assert!(del_res.is_ok());

        let read_after = CredentialStore::get_secret(&temp_dir, "nvidia_api_key").unwrap();
        assert_eq!(read_after, None);

        let _ = std::fs::remove_dir_all(&temp_dir);
        test_helpers::reset_test_mode();
    }

    #[test]
    fn test_credential_store_linux_keyring_absent_fails_closed() {
        use crate::platform::credentials::{CredentialStore, test_helpers};
        let _lock = test_helpers::TEST_LOCK.lock().unwrap();
        test_helpers::set_test_mode(2); // Absent

        let temp_dir =
            std::env::temp_dir().join(format!("tod_absent_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let store_res =
            CredentialStore::store_secret(&temp_dir, "nvidia_api_key", "nvapi-secret-absent-123");
        assert!(
            store_res.is_err(),
            "Keyring ausente DEVE falhar fechado (fail-closed)"
        );
        let err = store_res.err().unwrap();
        assert_eq!(err.error_code(), "CREDENTIAL_SECURITY_ERROR");

        // Verify that NO plaintext or insecure file was generated
        let modern_vault = temp_dir.join(".vault_secure.enc");
        assert!(
            !modern_vault.exists(),
            "Nenhum arquivo inseguro deve ser gerado no modo fail-closed"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
        test_helpers::reset_test_mode();
    }

    #[test]
    fn test_credential_store_linux_keyring_locked_fails_closed() {
        use crate::platform::credentials::{CredentialStore, test_helpers};
        let _lock = test_helpers::TEST_LOCK.lock().unwrap();
        test_helpers::set_test_mode(3); // Locked

        let temp_dir =
            std::env::temp_dir().join(format!("tod_locked_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let store_res =
            CredentialStore::store_secret(&temp_dir, "nvidia_api_key", "nvapi-secret-locked-123");
        assert!(store_res.is_err(), "Keyring bloqueado DEVE falhar fechado");
        let err = store_res.err().unwrap();
        assert_eq!(err.error_code(), "CREDENTIAL_SECURITY_ERROR");
        assert!(err.to_string().contains("bloqueado"));

        let modern_vault = temp_dir.join(".vault_secure.enc");
        assert!(
            !modern_vault.exists(),
            "Nenhum arquivo inseguro deve ser gerado quando o cofre estiver bloqueado"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
        test_helpers::reset_test_mode();
    }

    #[test]
    fn test_credential_store_linux_keyring_unavailable_fails_closed() {
        use crate::platform::credentials::{CredentialStore, test_helpers};
        let _lock = test_helpers::TEST_LOCK.lock().unwrap();
        test_helpers::set_test_mode(4); // Unavailable

        let temp_dir =
            std::env::temp_dir().join(format!("tod_unavail_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let store_res =
            CredentialStore::store_secret(&temp_dir, "nvidia_api_key", "nvapi-secret-unavail-123");
        assert!(
            store_res.is_err(),
            "Keyring indisponível DEVE falhar fechado"
        );
        let err = store_res.err().unwrap();
        assert_eq!(err.error_code(), "CREDENTIAL_SECURITY_ERROR");

        let _ = std::fs::remove_dir_all(&temp_dir);
        test_helpers::reset_test_mode();
    }

    #[test]
    fn test_credential_store_legacy_migration_recovery() {
        use crate::platform::credentials::{CredentialStore, test_helpers};
        let _lock = test_helpers::TEST_LOCK.lock().unwrap();
        test_helpers::reset_test_mode();
        let temp_dir =
            std::env::temp_dir().join(format!("tod_legacy_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        // Simulate legacy .vault_secure.enc exists on disk with saved key
        let mut mock_legacy = std::collections::HashMap::new();
        mock_legacy.insert(
            "nvidia_api_key".to_string(),
            "nvapi-legacy-migrated-key-456".to_string(),
        );

        let legacy_file = temp_dir.join(".vault_secure.enc");
        let write_res = CredentialStore::write_test_legacy_file(&legacy_file, &mock_legacy);
        assert!(write_res.is_ok(), "Falha ao gravar arquivo legado de teste");

        // get_secret should recover the key from legacy storage without data loss
        let recovered = CredentialStore::get_secret(&temp_dir, "nvidia_api_key");
        assert!(recovered.is_ok());
        assert_eq!(
            recovered.unwrap(),
            Some("nvapi-legacy-migrated-key-456".to_string())
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_cross_platform_binary_paths() {
        let linux_dirs = crate::platform::linux::LinuxPlatform::get_system_binary_dirs();
        assert!(!linux_dirs.is_empty());
        assert!(linux_dirs.contains(&std::path::PathBuf::from("/usr/bin")));

        let macos_dirs = crate::platform::macos::MacOSPlatform::get_system_binary_dirs();
        assert!(!macos_dirs.is_empty());
        assert!(macos_dirs.contains(&std::path::PathBuf::from("/opt/homebrew/bin")));
    }

    #[tokio::test]
    async fn test_agent_engines_discovery() {
        let agents = crate::engines::AgentManager::list_agents().await;
        assert_eq!(
            agents.len(),
            4,
            "Deve detectar exatamente os 4 agentes principais"
        );

        let codex = agents
            .iter()
            .find(|a| a.id == "codex")
            .expect("Codex deve estar presente");
        assert_eq!(codex.name, "OpenAI Codex");
        // is_subscription depende do login real da máquina; só é verdadeiro com login ChatGPT.
        assert_eq!(
            codex.is_subscription,
            codex.auth_method.as_deref() == Some("subscription")
        );

        let agy = agents
            .iter()
            .find(|a| a.id == "antigravity")
            .expect("Google Antigravity deve estar presente");
        assert_eq!(agy.name, "Google Antigravity");

        let claude = agents
            .iter()
            .find(|a| a.id == "claude_code")
            .expect("Claude Code deve estar presente");
        assert_eq!(claude.name, "Claude Code");

        let opencode = agents
            .iter()
            .find(|a| a.id == "opencode")
            .expect("OpenCode deve estar presente");
        assert_eq!(opencode.name, "OpenCode");
    }

    #[test]
    fn test_local_image_editing_engine() {
        let temp_dir =
            std::env::temp_dir().join(format!("tod_img_edit_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        // 1. Create a synthetic test image (200x150 RGBA)
        let mut img = image::RgbaImage::new(200, 150);
        for pixel in img.pixels_mut() {
            *pixel = image::Rgba([50, 100, 150, 255]);
        }
        let input_path = temp_dir.join("test_src.png");
        img.save(&input_path)
            .expect("Falha ao salvar imagem de teste");

        // 2. Perform editing: Crop to (10, 10, 100, 80), rotate 90 deg, brighten +20, resize to 120x120
        let output_path = temp_dir.join("test_edited.jpg");
        let edit_opts = crate::domain::ImageEditOptions {
            source_path: input_path.to_string_lossy().to_string(),
            output_path: Some(output_path.to_string_lossy().to_string()),
            crop: Some(crate::domain::CropArea {
                x: 10,
                y: 10,
                width: 100,
                height: 80,
            }),
            resize_width: Some(120),
            resize_height: Some(120),
            rotate_deg: Some(90),
            flip_horizontal: true,
            flip_vertical: false,
            brightness: Some(20),
            contrast: Some(10.0),
            saturation: Some(1.2),
            output_format: Some("jpg".into()),
            quality: Some(85),
        };

        let res =
            crate::engines::ImageEngine::edit_image(edit_opts).expect("Falha na edição de imagem");
        assert_eq!(res.width, 120);
        assert_eq!(res.height, 120);
        assert!(res.file_size_bytes > 0);
        assert!(std::path::Path::new(&res.output_path).exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_motion_composition_asset_integration() {
        let comp = crate::domain::MotionComposition {
            id: "comp-1".into(),
            title: "Vídeo Promocional".into(),
            width: 1080,
            height: 1080,
            fps: 30,
            duration_sec: 5.0,
            background_color: "#0B0F10".into(),
            scenes: vec![],
            audio_track: None,
            audio_tracks: vec![],
            fidelity: vec![],
        };
        let comp_json = serde_json::to_string(&comp).unwrap();

        let source_dir =
            std::env::temp_dir().join(format!("tod_asset_integration_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&source_dir).unwrap();
        let source_asset = source_dir.join("asset.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([21, 245, 186, 255]))
            .save(&source_asset)
            .unwrap();

        let updated_json = crate::commands::add_asset_to_motion_composition(
            comp_json,
            source_asset.to_string_lossy().to_string(),
            Some("zoom_in".into()),
        )
        .expect("Falha ao inserir asset na composição");

        let updated: crate::domain::MotionComposition =
            serde_json::from_str(&updated_json).unwrap();
        assert_eq!(updated.scenes.len(), 1);
        assert_eq!(updated.scenes[0].layers.len(), 1);
        assert_eq!(updated.scenes[0].layers[0].layer_type, "image");
        // O asset é copiado para a pasta gerenciada; o conteúdo aponta para a cópia.
        let managed = std::path::PathBuf::from(&updated.scenes[0].layers[0].content);
        assert!(managed.is_file());
        assert!(
            managed.starts_with(
                crate::platform::PathManager::assets_dir()
                    .canonicalize()
                    .unwrap()
            )
        );
        let _ = std::fs::remove_file(&managed);
        let _ = std::fs::remove_dir_all(&source_dir);
    }

    #[tokio::test]
    async fn test_motion_engine_render_with_image_layer() {
        let temp_dir =
            std::env::temp_dir().join(format!("tod_motion_img_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        // 1. Create a synthetic test image to be embedded as layer
        let mut img = image::RgbaImage::new(160, 90);
        for pixel in img.pixels_mut() {
            *pixel = image::Rgba([21, 245, 186, 255]); // Mint color
        }
        let image_layer_path = temp_dir.join("layer_badge.png");
        img.save(&image_layer_path)
            .expect("Falha ao salvar layer badge");

        // 2. Build composition with background and image layer
        let comp = crate::domain::MotionComposition {
            id: "comp-test".into(),
            title: "Motion com Imagem".into(),
            width: 320,
            height: 240,
            fps: 30,
            duration_sec: 1.0,
            background_color: "#0B0F10".into(),
            scenes: vec![crate::domain::MotionScene {
                id: "sc-1".into(),
                title: "Cena 1".into(),
                start_time: 0.0,
                duration_sec: 1.0,
                layers: vec![crate::domain::MotionLayer {
                    id: "l-img".into(),
                    layer_type: "image".into(),
                    name: "Badge".into(),
                    content: image_layer_path.to_string_lossy().to_string(),
                    start_time: 0.0,
                    duration_sec: 1.0,
                    x: 0.5,
                    y: 0.5,
                    width: 0.5,
                    height: 0.5,
                    opacity: 1.0,
                    scale: 1.0,
                    rotation: 0.0,
                    color: "#ffffff".into(),
                    asset_id: None,
                    font_size: None,
                    font_family: None,
                    font_weight: None,
                    text_align: None,
                    animation: Some(crate::domain::MotionAnimation {
                        effect: "fade_in".into(),
                        easing: "ease_in_out".into(),
                        duration_sec: 0.5,
                        delay_sec: 0.0,
                    }),
                    z_index: 0,
                    background_color: None,
                    border_radius: None,
                    border_width: None,
                    border_color: None,
                    gradient: None,
                    shadow: None,
                    component_type: None,
                    component_data: None,
                    tracks: vec![],
                    exit: None,
                    text_animation: None,
                }],
                transition_in: None,
                transition_out: None,
                camera: None,
            }],
            audio_track: None,
            audio_tracks: vec![],
            fidelity: vec![],
        };

        let opts = crate::domain::RenderMotionOptions {
            project_id: None,
            composition_json: serde_json::to_string(&comp).unwrap(),
            source_json: None,
            output_filename: "motion_with_image.mp4".into(),
            format: "mp4".into(),
            quality: "standard".into(),
            authored_json: None,
        };

        let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let res =
            crate::engines::MotionEngine::render_to_mp4(&opts, &temp_dir, cancel_token, |_| {})
                .await;
        assert!(
            res.is_ok(),
            "Renderização com camada de imagem deve ter sucesso: {:?}",
            res.err()
        );

        let out_video = temp_dir.join("motion_with_image.mp4");
        assert!(out_video.exists(), "Vídeo MP4 gerado deve existir no disco");
        let meta = std::fs::metadata(&out_video).unwrap();
        assert!(
            meta.len() > 1000,
            "Vídeo MP4 deve possuir tamanho válido maior que 1KB"
        );

        // Verify video stream validity via MediaEngine
        let probe = crate::engines::MediaEngine::probe(&out_video.to_string_lossy()).await;
        assert!(
            probe.is_ok(),
            "Probe FFprobe deve aprovar o vídeo MP4 gerado"
        );
        let info = probe.unwrap();
        assert_eq!(info.format_name, "mov,mp4,m4a,3gp,3g2,mj2");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn test_reference_engine_multimodal_inspection() {
        let temp_dir =
            std::env::temp_dir().join(format!("arce_test_refs_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&temp_dir);

        // 1. Synthetic image reference
        let img_path = temp_dir.join("sample_product.png");
        let mut img = image::RgbaImage::new(128, 128);
        for p in img.pixels_mut() {
            *p = image::Rgba([15, 245, 186, 255]);
        }
        img.save(&img_path)
            .expect("Falha ao salvar sample_product.png");

        let img_ref = crate::engines::ReferenceEngine::inspect_reference_file(
            &img_path,
            crate::domain::ReferencePurpose::Product,
            "codex",
            "black-forest-labs/flux.1-schnell",
        )
        .expect("Falha ao inspecionar imagem");

        assert_eq!(img_ref.file_type, crate::domain::ReferenceFileType::Image);
        assert_eq!(img_ref.width, Some(128));
        assert_eq!(img_ref.height, Some(128));
        assert!(
            img_ref.preview_data_url.is_some(),
            "Thumbnail base64 deve ser gerado"
        );
        assert!(img_ref.compatibility.agent_compatible);
        assert_eq!(img_ref.compatibility.mode, "multimodal_vision");

        // 2. Synthetic text document reference
        let txt_path = temp_dir.join("brand_guidelines.txt");
        let doc_text = "DIRETRIZES DA MARCA: Usar iluminação minimalista, tons neon mint (#15F5BA) e fundo preto fosco.";
        std::fs::write(&txt_path, doc_text).expect("Falha ao salvar txt");

        let txt_ref = crate::engines::ReferenceEngine::inspect_reference_file(
            &txt_path,
            crate::domain::ReferencePurpose::BrandIdentity,
            "codex",
            "black-forest-labs/flux.1-schnell",
        )
        .expect("Falha ao inspecionar documento txt");

        assert_eq!(txt_ref.file_type, crate::domain::ReferenceFileType::Text);
        assert_eq!(txt_ref.extraction_status, "ready");
        assert_eq!(txt_ref.extracted_text.as_deref(), Some(doc_text));
        assert!(txt_ref.compatibility.agent_compatible);

        // 3. Batch inspection
        let batch_items = vec![
            (
                img_path.to_string_lossy().to_string(),
                crate::domain::ReferencePurpose::Product,
            ),
            (
                txt_path.to_string_lossy().to_string(),
                crate::domain::ReferencePurpose::Instructions,
            ),
        ];

        let batch_results = crate::engines::ReferenceEngine::inspect_multiple(
            &batch_items,
            "antigravity",
            "stabilityai/stable-diffusion-3.5-large",
        )
        .expect("Falha ao inspecionar lote de referências");

        assert_eq!(batch_results.len(), 2);
        assert_eq!(
            batch_results[0].file_type,
            crate::domain::ReferenceFileType::Image
        );
        assert_eq!(
            batch_results[1].file_type,
            crate::domain::ReferenceFileType::Text
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_generation_history_metadata_and_references() {
        let db = crate::storage::Db::new_in_memory().expect("Falha ao abrir db in-memory");

        let sample_ref = crate::domain::ProcessedReference {
            id: "ref-1".into(),
            file_path: "/tmp/sample.png".into(),
            file_name: "sample.png".into(),
            file_size_bytes: 4096,
            file_type: crate::domain::ReferenceFileType::Image,
            mime_type: "image/png".into(),
            purpose: crate::domain::ReferencePurpose::Product,
            preview_data_url: None,
            width: Some(512),
            height: Some(512),
            page_count: None,
            extracted_text: None,
            extraction_status: "ready".into(),
            compatibility: crate::domain::ReferenceCompatibility {
                agent_compatible: true,
                image_model_compatible: false,
                mode: "multimodal_vision".into(),
                notes: "Visual multimodal".into(),
            },
        };

        let gen_opts = crate::domain::NvidiaImageGenOptions {
            prompt: "Foto de perfume".into(),
            negative_prompt: None,
            style_preset: Some("Publicitário".into()),
            aspect_ratio: "1:1".into(),
            width: 1024,
            height: 1024,
            steps: Some(4),
            cfg_scale: Some(1.0),
            seed: Some(42),
            samples: 1,
            model_id: Some("black-forest-labs/flux.1-schnell".into()),
            references: Some(vec![sample_ref]),
        };

        let entry = crate::domain::CreativeGenerationHistoryEntry {
            id: "hist-1".into(),
            project_id: None,
            provider: "nvidia".into(),
            model: "black-forest-labs/flux.1-schnell".into(),
            modality: "image".into(),
            prompt: "Foto de perfume".into(),
            negative_prompt: None,
            parameters_json: Some(serde_json::to_string(&gen_opts).unwrap()),
            output_path: Some("/tmp/out.png".into()),
            duration_ms: 850,
            status: "success".into(),
            error: None,
            created_at: "2026-10-29T12:00:00Z".into(),
        };

        db.insert_generation_history(&entry)
            .expect("Falha ao inserir histórico");

        let list = db
            .list_generation_history(Some("image"), Some(10))
            .expect("Falha ao listar");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].output_path.as_deref(), Some("/tmp/out.png"));

        // Verify deserialization of stored parameters with references
        let parsed: crate::domain::NvidiaImageGenOptions =
            serde_json::from_str(&list[0].parameters_json.clone().unwrap())
                .expect("Falha ao desserializar");
        assert_eq!(parsed.references.unwrap().len(), 1);
    }

    #[test]
    fn motion_managed_paths_stay_under_tools_on_desk_data_and_cache() {
        let data_path = crate::platform::PathManager::app_root_dir();
        let cache_path = crate::platform::PathManager::cache_dir();
        assert_eq!(
            crate::platform::PathManager::motion_runtime_dir(),
            data_path.join("motion").join("runtime")
        );
        assert_eq!(
            crate::platform::PathManager::motion_browser_dir(),
            cache_path.join("motion").join("playwright-browsers")
        );
        assert_eq!(
            crate::platform::PathManager::motion_project_dir("project-1"),
            data_path.join("projects").join("motion").join("project-1")
        );
    }

    #[test]
    fn motion_dependency_installs_only_the_exact_official_local_packages() {
        assert_eq!(
            crate::engines::DependencyManager::motion_package_install_specs(),
            vec![
                "@technomanceer/motion-core@1.1.1",
                "@technomanceer/motion-cli@1.1.1",
                "@technomanceer/motion-studio@1.1.1",
                "@technomanceer/motion-studio-skills@1.1.1",
            ]
        );
        let npm_args = crate::engines::DependencyManager::motion_npm_install_args(
            std::path::Path::new("/tmp/toolsondesk-motion-runtime"),
        );
        assert_eq!(
            npm_args
                .iter()
                .map(|value| value.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            vec![
                "ci",
                "--prefix",
                "/tmp/toolsondesk-motion-runtime",
                "--ignore-scripts",
                "--no-audit",
                "--no-fund",
                "--global=false",
            ]
        );
        // The embedded lockfile must pin exactly the four official packages, every entry with an
        // integrity hash and resolved from the public npm registry only.
        let lock: serde_json::Value =
            serde_json::from_str(crate::engines::DependencyManager::MOTION_RUNTIME_LOCKFILE)
                .expect("embedded lockfile is valid JSON");
        let packages = lock["packages"].as_object().expect("packages");
        for package in [
            "motion-core",
            "motion-cli",
            "motion-studio",
            "motion-studio-skills",
        ] {
            let entry = &packages[&format!("node_modules/@technomanceer/{package}")];
            assert_eq!(entry["version"], "1.1.1", "{package}");
        }
        for (path, entry) in packages.iter().filter(|(path, _)| !path.is_empty()) {
            assert!(
                entry["integrity"]
                    .as_str()
                    .is_some_and(|value| value.starts_with("sha512-")),
                "{path} must have a sha512 integrity"
            );
            assert!(
                entry["resolved"]
                    .as_str()
                    .is_some_and(|value| value.starts_with("https://registry.npmjs.org/")),
                "{path} must resolve from the public npm registry"
            );
        }
        assert!(packages.contains_key("node_modules/playwright-core"));
        assert_eq!(
            crate::engines::DependencyManager::motion_studio_init_args(),
            vec!["init", "--profile=interactive", "--agents=codex", "--json"]
        );
    }

    #[test]
    fn motion_project_source_preserves_briefing_storyboard_scene_graph_and_asset_provenance() {
        use crate::domain::{
            MotionAgentSource, MotionProjectSource, MotionSourceAsset, MotionStoryboardScene,
        };

        let source = MotionProjectSource {
            schema_version: 1,
            briefing: "Vídeo Big O educativo".into(),
            original_prompt: Some("Explique Big O".into()),
            storyboard: vec![MotionStoryboardScene {
                id: "scene-1".into(),
                title: "Abertura".into(),
                start_time: 0.0,
                duration_sec: 2.0,
                narration: Some("Complexidade constante".into()),
                visual_description: "Um cartão entra pela esquerda".into(),
            }],
            scene_graph: crate::domain::MotionComposition {
                id: "big-o".into(),
                title: "Big O".into(),
                width: 1080,
                height: 1920,
                fps: 30,
                duration_sec: 2.0,
                background_color: "#0B0F10".into(),
                scenes: vec![],
                audio_track: None,
                audio_tracks: vec![],
                fidelity: vec![],
            },
            assets: vec![MotionSourceAsset {
                id: "logo".into(),
                name: "Logo".into(),
                file_path: "assets/logo.svg".into(),
                mime_type: "image/svg+xml".into(),
                sha256: "a".repeat(64),
            }],
            agent: MotionAgentSource {
                id: "codex".into(),
                name: "Codex".into(),
                model: Some("authenticated-session".into()),
                skill: "explainer-motion".into(),
            },
            authored: Some(serde_json::json!({
                "schema": "toolsondesk-authored@1",
                "title": "Explicação de Big O",
            })),
        };

        let encoded = serde_json::to_string(&source).unwrap();
        let decoded: MotionProjectSource = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.briefing, source.briefing);
        assert_eq!(
            decoded.storyboard[0].narration,
            source.storyboard[0].narration
        );
        assert_eq!(decoded.scene_graph.id, "big-o");
        assert_eq!(decoded.assets[0].sha256.len(), 64);
        assert_eq!(decoded.agent.skill, "explainer-motion");
        assert_eq!(decoded.original_prompt.as_deref(), Some("Explique Big O"));
        assert_eq!(decoded.authored.as_ref().unwrap()["title"], "Explicação de Big O");
    }

    #[tokio::test]
    async fn motion_preview_reports_a_structured_error_when_the_runtime_is_not_prepared() {
        use crate::domain::RenderMotionOptions;
        let db = Db::new_in_memory().unwrap();
        let composition = serde_json::json!({
            "id": "p", "title": "p", "width": 640, "height": 360, "fps": 25, "duration_sec": 2.0,
            "background_color": "#0B0F10",
            "scenes": [{ "id": "s", "title": "s", "start_time": 0.0, "duration_sec": 2.0, "layers": [] }],
            "audio_track": null
        });
        let options = RenderMotionOptions {
            project_id: None,
            source_json: None,
            composition_json: composition.to_string(),
            output_filename: "preview.mp4".into(),
            format: "mp4".into(),
            quality: "standard".into(),
            authored_json: None,
        };
        // A broken composition is rejected before anything else runs.
        let mut broken = options.clone();
        broken.composition_json = "{not json".into();
        assert!(
            crate::engines::MotionStudioManager::preview_html(&broken, &db)
                .await
                .is_err()
        );
        if crate::engines::DependencyManager::is_motion_studio_installed() {
            return; // runtime present on this machine: the check below only applies to clean ones
        }
        let error = crate::engines::MotionStudioManager::preview_html(&options, &db)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("[MOTION_RUNTIME_UNAVAILABLE]"), "{error}");
    }
}
