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
            ..Default::default()
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Falha ao calcular spec");
        assert_eq!(spec.cols, 2);
        assert!(spec.rows >= 1);
        assert!(spec.pages >= 2);
        assert!(spec.dpi > 0);

        let out = PosterEngine::generate_pdf(&options, None, |_| {}).expect("Falha ao gerar PDF");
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
            ..Default::default()
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Cálculo do spec falhou");
        assert_eq!(spec.cols, 4);
        assert_eq!(spec.rows, 3);
        assert_eq!(spec.pages, 12);
        assert_eq!(spec.total_w_cm, 74.5);
        assert!((spec.total_h_cm - 82.0).abs() < 0.2);
        assert!((spec.human_scale_ratio - 2.19).abs() < 0.1);

        let out =
            PosterEngine::generate_pdf(&options, None, |_| {}).expect("Falha ao gerar PDF 4x3");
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

        // Advanced SSRF Bypasses (Authority injection, IPv6 brackets, decimal/octal evasion)
        assert!(DownloadEngine::validate_url("http://user:pass@127.0.0.1:8080/admin").is_err());
        assert!(DownloadEngine::validate_url("http://attacker:secret@localhost/secret").is_err());
        assert!(DownloadEngine::validate_url("http://foo:bar@192.168.0.1/status").is_err());
        assert!(DownloadEngine::validate_url("http://[::1]:8080/test").is_err());
        assert!(DownloadEngine::validate_url("http://2130706433/").is_err()); // 127.0.0.1 in integer
        assert!(DownloadEngine::validate_url("http://0177.0.0.1/").is_err()); // octal 127.0.0.1
    }

    #[test]
    fn test_poster_engine_webp_support() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_poster_webp_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let webp_path = temp_dir.join("test.webp");
        let pdf_path = temp_dir.join("output_webp.pdf");

        // Create a 200x200 image and encode as WebP
        let img = image::DynamicImage::ImageRgb8(RgbImage::from_fn(200, 200, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        }));
        img.save_with_format(&webp_path, image::ImageFormat::WebP)
            .expect("Falha ao salvar WebP");

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 2,
            width_cm: 40.0,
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
            source_path: webp_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
            ..Default::default()
        };

        let spec =
            PosterEngine::calculate_spec(&options).expect("Spec de WebP deve calcular com sucesso");
        assert_eq!(spec.cols, 2);
        assert_eq!(spec.img_w, 200);
        assert_eq!(spec.img_h, 200);

        let out = PosterEngine::generate_pdf(&options, None, |_| {})
            .expect("PDF a partir de WebP deve ser gerado");
        assert!(std::path::Path::new(&out).exists());

        let doc = lopdf::Document::load(&out).expect("PDF gerado deve ser válido no lopdf");
        let pages = doc.get_pages();
        assert_eq!(pages.len(), spec.pages as usize);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_poster_engine_cancellation_cleanup() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_poster_cancel_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("input.png");
        let pdf_path = temp_dir.join("cancelled.pdf");

        let img = RgbImage::from_fn(300, 300, |_, _| Rgb([200, 200, 200]));
        img.save(&img_path).unwrap();

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 3,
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
            source_path: img_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
            ..Default::default()
        };

        // Create an already-cancelled token
        let cancel_token = Arc::new(AtomicBool::new(true));
        let res = PosterEngine::generate_pdf(&options, Some(cancel_token), |_| {});
        assert!(res.is_err());
        match res {
            Err(crate::error::AppError::Canceled) => {}
            other => panic!("Esperado AppError::Canceled, obtido {:?}", other),
        }

        // Target PDF should be deleted on cancellation
        assert!(
            !pdf_path.exists(),
            "Arquivo parcial deve ser removido após cancelamento"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_poster_geometric_continuity_and_pdf_structure() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_poster_geom_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("geom_input.png");
        let pdf_path = temp_dir.join("geom_output.pdf");

        // 800 x 600 image with distinct grid lines
        let mut img = RgbImage::new(800, 600);
        for (x, y, pixel) in img.enumerate_pixels_mut() {
            let on_grid = (x % 50 == 0) || (y % 50 == 0);
            *pixel = if on_grid {
                Rgb([0, 0, 0])
            } else {
                Rgb([240, 240, 240])
            };
        }
        img.save(&img_path).unwrap();

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Retrato".into(),
            mode: "Por páginas".into(),
            cols: 3,
            width_cm: 56.0,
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
            source_path: img_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
            ..Default::default()
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Cálculo do spec");
        assert_eq!(spec.cols, 3);
        assert_eq!(spec.paper_w_mm, 210.0);
        assert_eq!(spec.paper_h_mm, 297.0);

        // Verification of math: SW = CW - OV = (210 - 20) - 5 = 185 mm. Total width = 3 * 185 + 5 = 560 mm = 56.0 cm.
        assert_eq!(spec.total_w_cm, 56.0);
        assert_eq!(spec.useful_w_mm, 190.0);
        assert_eq!(spec.useful_h_mm, 277.0);

        let out = PosterEngine::generate_pdf(&options, None, |_| {}).expect("Geração do PDF");
        let doc = lopdf::Document::load(&out).expect("Carregamento do PDF via lopdf");

        let pages = doc.get_pages();
        assert_eq!(pages.len(), spec.pages as usize);

        // Verify physical dimensions in points for each page: A4 in points = 210 * 72 / 25.4 = 595.276, 297 * 72 / 25.4 = 841.890
        let expected_pw_pt = 210.0 * 72.0 / 25.4;
        let expected_ph_pt = 297.0 * 72.0 / 25.4;

        for (_page_num, page_id) in pages {
            let page_dict = doc.get_dictionary(page_id).expect("Dicionário da página");
            if let Ok(media_box) = page_dict.get(b"MediaBox") {
                if let Ok(arr) = media_box.as_array() {
                    assert_eq!(arr.len(), 4);
                    let w_pt = arr[2]
                        .as_float()
                        .map(|v| v as f64)
                        .or_else(|_| arr[2].as_i64().map(|v| v as f64))
                        .unwrap();
                    let h_pt = arr[3]
                        .as_float()
                        .map(|v| v as f64)
                        .or_else(|_| arr[3].as_i64().map(|v| v as f64))
                        .unwrap();
                    assert!(
                        (w_pt - expected_pw_pt).abs() < 1.0,
                        "Largura física da página em pt deve ser A4"
                    );
                    assert!(
                        (h_pt - expected_ph_pt).abs() < 1.0,
                        "Altura física da página em pt deve ser A4"
                    );
                }
            }
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_poster_landscape_orientation_dimensions() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_poster_land_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("land_input.png");
        let pdf_path = temp_dir.join("land_output.pdf");

        let img = RgbImage::from_fn(400, 200, |_, _| Rgb([100, 150, 200]));
        img.save(&img_path).unwrap();

        let options = PosterOptions {
            paper: "A4".into(),
            custom_w_mm: None,
            custom_h_mm: None,
            orientation: "Paisagem".into(),
            mode: "Por páginas".into(),
            cols: 2,
            width_cm: 50.0,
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
            source_path: img_path.to_str().unwrap().into(),
            target_pdf: pdf_path.to_str().unwrap().into(),
            ..Default::default()
        };

        let spec = PosterEngine::calculate_spec(&options).expect("Cálculo Paisagem");
        // In landscape, width and height of A4 paper swap (297 x 210)
        assert_eq!(spec.paper_w_mm, 297.0);
        assert_eq!(spec.paper_h_mm, 210.0);

        let out = PosterEngine::generate_pdf(&options, None, |_| {}).expect("Geração Paisagem");
        let doc = lopdf::Document::load(&out).expect("Leitura Paisagem lopdf");
        let pages = doc.get_pages();
        let expected_pw_pt = 297.0 * 72.0 / 25.4;
        let expected_ph_pt = 210.0 * 72.0 / 25.4;

        for (_page_num, page_id) in pages {
            let page_dict = doc.get_dictionary(page_id).unwrap();
            let media_box = page_dict.get(b"MediaBox").unwrap().as_array().unwrap();
            let w_pt = media_box[2]
                .as_float()
                .map(|v| v as f64)
                .or_else(|_| media_box[2].as_i64().map(|v| v as f64))
                .unwrap();
            let h_pt = media_box[3]
                .as_float()
                .map(|v| v as f64)
                .or_else(|_| media_box[3].as_i64().map(|v| v as f64))
                .unwrap();
            assert!((w_pt - expected_pw_pt).abs() < 1.0);
            assert!((h_pt - expected_ph_pt).abs() < 1.0);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_mission_24_rasterbator_sheets_and_human_scale() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_mission_24_poster_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        // 1. Create 3 test images: horizontal (1200x600, AR=2.0), vertical (600x900, AR=0.6667), square (800x800, AR=1.0)
        let horiz_path = temp_dir.join("horiz_1200x600.png");
        let vert_path = temp_dir.join("vert_600x900.png");
        let sq_path = temp_dir.join("sq_800x800.png");

        let img_h = RgbImage::from_fn(1200, 600, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 100])
        });
        img_h.save(&horiz_path).unwrap();

        let img_v = RgbImage::from_fn(600, 900, |x, y| {
            Rgb([(x % 256) as u8, 150, (y % 256) as u8])
        });
        img_v.save(&vert_path).unwrap();

        let img_s = RgbImage::from_fn(800, 800, |x, y| {
            Rgb([200, (x % 256) as u8, (y % 256) as u8])
        });
        img_s.save(&sq_path).unwrap();

        // 2. Test "Na largura" with 1, 2, 4, 8 sheets on horizontal, vertical, and square images
        for sheets_w in [1, 2, 4, 8] {
            let mut opts = PosterOptions::default();
            opts.source_path = horiz_path.to_str().unwrap().into();
            opts.sheets_axis = Some("Na largura".into());
            opts.sheets_count = Some(sheets_w);
            opts.margin_mm = 10.0;
            opts.overlap_mm = 5.0;

            let spec = PosterEngine::calculate_spec(&opts).expect("Spec Na largura horizontal");
            assert_eq!(
                spec.cols, sheets_w,
                "Cols deve corresponder exatamente a sheets_count na largura"
            );
            assert!(spec.rows >= 1, "Rows deve ser pelo menos 1");
            assert_eq!(spec.pages, spec.cols * spec.rows);
            // Verify aspect ratio preservation
            let calc_ar = spec.total_w_cm / spec.total_h_cm;
            assert!(
                (calc_ar - 2.0).abs() < 0.05,
                "Proporção da imagem horizontal (2.0) deve ser preservada: foi {}",
                calc_ar
            );
        }

        // 3. Test "Na altura" with 2, 3, 5 sheets on vertical, horizontal, and square images
        for sheets_h in [2, 3, 5] {
            let mut opts = PosterOptions::default();
            opts.source_path = vert_path.to_str().unwrap().into();
            opts.sheets_axis = Some("Na altura".into());
            opts.sheets_count = Some(sheets_h);
            opts.margin_mm = 10.0;
            opts.overlap_mm = 5.0;

            let spec = PosterEngine::calculate_spec(&opts).expect("Spec Na altura vertical");
            assert_eq!(
                spec.rows, sheets_h,
                "Rows deve corresponder exatamente a sheets_count na altura"
            );
            assert!(spec.cols >= 1, "Cols deve ser pelo menos 1");
            assert_eq!(spec.pages, spec.cols * spec.rows);
            // Verify aspect ratio preservation: vert is 600/900 = 0.6667
            let calc_ar = spec.total_w_cm / spec.total_h_cm;
            assert!(
                (calc_ar - (600.0 / 900.0)).abs() < 0.05,
                "Proporção vertical (0.667) deve ser preservada: foi {}",
                calc_ar
            );
        }

        // 4. Test Paper sizes: A4, A3, Personalizado, in Retrato and Paisagem
        {
            // A3 in Paisagem
            let mut opts_a3 = PosterOptions::default();
            opts_a3.source_path = sq_path.to_str().unwrap().into();
            opts_a3.paper = "A3".into();
            opts_a3.orientation = "Paisagem".into();
            opts_a3.sheets_axis = Some("Na largura".into());
            opts_a3.sheets_count = Some(3);
            let spec_a3 = PosterEngine::calculate_spec(&opts_a3).expect("Spec A3 Paisagem");
            assert_eq!(spec_a3.paper_w_mm, 420.0);
            assert_eq!(spec_a3.paper_h_mm, 297.0);
            assert_eq!(spec_a3.cols, 3);

            // Personalizado (e.g. 250 x 250 mm)
            let mut opts_custom = PosterOptions::default();
            opts_custom.source_path = sq_path.to_str().unwrap().into();
            opts_custom.paper = "Personalizado".into();
            opts_custom.custom_w_mm = Some(250.0);
            opts_custom.custom_h_mm = Some(250.0);
            opts_custom.sheets_axis = Some("Na altura".into());
            opts_custom.sheets_count = Some(4);
            let spec_custom =
                PosterEngine::calculate_spec(&opts_custom).expect("Spec Personalizado");
            assert_eq!(spec_custom.paper_w_mm, 250.0);
            assert_eq!(spec_custom.paper_h_mm, 250.0);
            assert_eq!(spec_custom.rows, 4);
            assert_eq!(spec_custom.cols, 4); // square image with square paper -> 4x4
        }

        // 5. Test margins and overlap variations (including zero margin & zero overlap)
        {
            let mut opts_zero = PosterOptions::default();
            opts_zero.source_path = sq_path.to_str().unwrap().into();
            opts_zero.margin_mm = 0.0;
            opts_zero.overlap_mm = 0.0;
            opts_zero.sheets_axis = Some("Na largura".into());
            opts_zero.sheets_count = Some(2);
            let spec_zero = PosterEngine::calculate_spec(&opts_zero).expect("Spec zero margins");
            assert_eq!(spec_zero.useful_w_mm, spec_zero.paper_w_mm);
            assert_eq!(spec_zero.useful_h_mm, spec_zero.paper_h_mm);

            let mut opts_custom_margin = PosterOptions::default();
            opts_custom_margin.source_path = sq_path.to_str().unwrap().into();
            opts_custom_margin.margin_mm = 15.0;
            opts_custom_margin.overlap_mm = 8.0;
            opts_custom_margin.sheets_axis = Some("Na largura".into());
            opts_custom_margin.sheets_count = Some(4);
            let spec_cm =
                PosterEngine::calculate_spec(&opts_custom_margin).expect("Spec custom margin");
            assert_eq!(spec_cm.useful_w_mm, 210.0 - 30.0); // 180 mm
            assert_eq!(spec_cm.useful_h_mm, 297.0 - 30.0); // 267 mm
        }

        // 6. Test Human heights: 120, 150, 180, 210 cm
        // Must verify scale ratio and that changing human height does NOT alter poster geometry
        {
            let mut opts_human = PosterOptions::default();
            opts_human.source_path = horiz_path.to_str().unwrap().into();
            opts_human.sheets_axis = Some("Na largura".into());
            opts_human.sheets_count = Some(4);
            opts_human.margin_mm = 10.0;
            opts_human.overlap_mm = 5.0;

            let base_spec = PosterEngine::calculate_spec(&opts_human).expect("Base spec");
            for h_cm in [120.0, 150.0, 180.0, 210.0] {
                opts_human.human_height_cm = Some(h_cm);
                let spec_h =
                    PosterEngine::calculate_spec(&opts_human).expect("Spec com altura humana");
                assert_eq!(
                    spec_h.cols, base_spec.cols,
                    "cols deve ser invariante à altura humana"
                );
                assert_eq!(
                    spec_h.rows, base_spec.rows,
                    "rows deve ser invariante à altura humana"
                );
                assert_eq!(
                    spec_h.total_w_cm, base_spec.total_w_cm,
                    "total_w_cm invariante"
                );
                assert_eq!(
                    spec_h.total_h_cm, base_spec.total_h_cm,
                    "total_h_cm invariante"
                );
                assert_eq!(spec_h.pages, base_spec.pages, "pages invariante");
                assert_eq!(spec_h.dpi, base_spec.dpi, "dpi invariante");
                assert_eq!(spec_h.human_height_cm, Some(h_cm));
                let expected_ratio = h_cm / base_spec.total_h_cm;
                assert!((spec_h.human_scale_ratio - expected_ratio).abs() < 1e-4);
            }
        }

        // 7. Test PDF Generation and Geometric Consistency with lopdf
        {
            let pdf_out = temp_dir.join("test_mission_24_export.pdf");
            let mut opts_pdf = PosterOptions::default();
            opts_pdf.source_path = horiz_path.to_str().unwrap().into();
            opts_pdf.target_pdf = pdf_out.to_str().unwrap().into();
            opts_pdf.sheets_axis = Some("Na largura".into());
            opts_pdf.sheets_count = Some(4);
            opts_pdf.crop_marks = true;
            opts_pdf.page_numbers = true;

            let spec_pdf = PosterEngine::calculate_spec(&opts_pdf).expect("Spec para PDF");
            let out_path =
                PosterEngine::generate_pdf(&opts_pdf, None, |_| {}).expect("Geração real do PDF");
            assert!(std::path::Path::new(&out_path).exists());

            let doc = Document::load(&out_path).expect("Leitura do PDF via lopdf");
            let pages = doc.get_pages();
            assert_eq!(
                pages.len(),
                spec_pdf.pages as usize,
                "Contagem de páginas no PDF deve ser idêntica a spec.pages"
            );

            let expected_pw_pt = 210.0 * 72.0 / 25.4;
            let expected_ph_pt = 297.0 * 72.0 / 25.4;
            for (_num, page_id) in pages {
                let p_dict = doc.get_dictionary(page_id).unwrap();
                let mbox = p_dict.get(b"MediaBox").unwrap().as_array().unwrap();
                let w_pt = mbox[2]
                    .as_float()
                    .map(|v| v as f64)
                    .or_else(|_| mbox[2].as_i64().map(|v| v as f64))
                    .unwrap();
                let h_pt = mbox[3]
                    .as_float()
                    .map(|v| v as f64)
                    .or_else(|_| mbox[3].as_i64().map(|v| v as f64))
                    .unwrap();
                assert!((w_pt - expected_pw_pt).abs() < 1.0);
                assert!((h_pt - expected_ph_pt).abs() < 1.0);
            }
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_poster_quality_lossless_flate_and_jpeg_modes() {
        let temp_dir =
            std::env::temp_dir().join(format!("test_poster_quality_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();

        let img_path = temp_dir.join("input_sample.png");
        let img = RgbImage::from_fn(1080, 1280, |x, y| {
            Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        img.save(&img_path).unwrap();

        // 1. Verify calculate_spec DPI guidance and recommended resolutions
        let mut opts = PosterOptions::default();
        opts.source_path = img_path.to_str().unwrap().into();
        opts.sheets_axis = Some("Na largura".into());
        opts.sheets_count = Some(4);
        opts.margin_mm = 10.0;
        opts.overlap_mm = 5.0;

        let spec = PosterEngine::calculate_spec(&opts).expect("calculate_spec");
        assert_eq!(spec.cols, 4);
        assert_eq!(spec.rows, 4);
        assert_eq!(spec.dpi, 37); // exactly 37 DPI as in regression case
        assert!(spec.low_dpi);
        assert!(spec.recommended_res_150_dpi.is_some());
        assert!(spec.recommended_res_300_dpi.is_some());
        assert!(spec.dpi_assessment.is_some());

        // 2. Test Lossless FlateDecode Export
        let pdf_lossless_path = temp_dir.join("output_lossless.pdf");
        opts.target_pdf = pdf_lossless_path.to_str().unwrap().into();
        opts.export_quality = Some("lossless".into());

        let out_lossless =
            PosterEngine::generate_pdf(&opts, None, |_| {}).expect("Geração PDF Lossless");
        assert!(std::path::Path::new(&out_lossless).exists());

        let doc_lossless = Document::load(&out_lossless).expect("Carregamento PDF Lossless lopdf");
        let mut found_flate = false;
        for (_id, object) in &doc_lossless.objects {
            if let Ok(stream) = object.as_stream() {
                if let Ok(filter) = stream.dict.get(b"Filter") {
                    if let Ok(name) = filter.as_name() {
                        if name == b"FlateDecode" {
                            found_flate = true;
                        }
                    }
                }
            }
        }
        assert!(
            found_flate,
            "PDF Lossless deve conter imagens com /Filter /FlateDecode"
        );

        // 3. Test High Quality JPEG Export
        let pdf_jpeg_path = temp_dir.join("output_jpeg.pdf");
        opts.target_pdf = pdf_jpeg_path.to_str().unwrap().into();
        opts.export_quality = Some("high".into());

        let out_jpeg = PosterEngine::generate_pdf(&opts, None, |_| {}).expect("Geração PDF JPEG");
        assert!(std::path::Path::new(&out_jpeg).exists());

        let doc_jpeg = Document::load(&out_jpeg).expect("Carregamento PDF JPEG lopdf");
        let mut found_dct = false;
        for (_id, object) in &doc_jpeg.objects {
            if let Ok(stream) = object.as_stream() {
                if let Ok(filter) = stream.dict.get(b"Filter") {
                    if let Ok(name) = filter.as_name() {
                        if name == b"DCTDecode" {
                            found_dct = true;
                        }
                    }
                }
            }
        }
        assert!(
            found_dct,
            "PDF JPEG deve conter imagens com /Filter /DCTDecode"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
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

    #[test]
    fn test_generation_history_metadata_and_references() {
        let db = crate::storage::Db::new_in_memory().expect("Falha ao abrir db in-memory");

        let entry = crate::domain::CreativeGenerationHistoryEntry {
            id: "hist-1".into(),
            project_id: None,
            provider: "local".into(),
            model: "utility-converter".into(),
            modality: "image".into(),
            prompt: "Foto de teste".into(),
            negative_prompt: None,
            parameters_json: Some(r#"{"width": 1024, "height": 1024}"#.into()),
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
        assert!(list[0].parameters_json.as_ref().unwrap().contains("1024"));
    }
}
