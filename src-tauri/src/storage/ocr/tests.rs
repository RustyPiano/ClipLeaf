use super::*;
use crate::storage::test_support::{memory, test_item};
use crate::storage::{ClipItem, ContentType};

fn image(id: &str, time: i64) -> ClipItem {
    ClipItem {
        content_type: ContentType::Image,
        source_app: Some("Camera".into()),
        ..test_item(id, id.as_bytes(), time, true, Some(1))
    }
}

#[test]
fn new_images_precede_backfill_in_reverse_copy_order() {
    let storage = memory();
    storage.insert(&image("older", 1), 100).unwrap();
    storage.insert(&image("newer", 2), 100).unwrap();
    let (sender, receiver) = mpsc::channel();
    crate::storage::image_queue::Queue::text(sender)
        .attach(&storage)
        .unwrap();
    let mut old = backlog(&storage.conn, "image_text").unwrap();
    storage.insert(&image("incoming", 0), 100).unwrap();
    for expected in ["incoming", "newer", "older"] {
        let actual = next_image(&receiver, &mut old, Duration::ZERO, || Ok(true)).unwrap();
        assert_eq!(actual.as_deref(), Some(expected));
    }
    assert!(old.is_empty());
}

#[test]
fn deleted_or_replaced_images_reject_results_and_empty_results_finish() {
    let mut storage = memory();
    storage.insert(&image("first", 1), 100).unwrap();
    let pending = load(&storage.conn, "first").unwrap().unwrap();
    let result = Recognition::new(&[]).unwrap();
    let save = |db: &Connection| result.save(db, "first", &pending).unwrap();
    storage.delete("first").unwrap();
    assert!(!save(&storage.conn));
    storage
        .insert(
            &ClipItem {
                content: b"changed".to_vec(),
                ..image("first", 2)
            },
            100,
        )
        .unwrap();
    assert!(!save(&storage.conn));
    let current = load(&storage.conn, "first").unwrap().unwrap();
    assert!(matches!(
        platform::recognize(&current.item.content),
        Err(Failure::Decode)
    ));
    assert!(result.save(&storage.conn, "first", &current).unwrap());
    assert!(backlog(&storage.conn, "image_text").unwrap().is_empty());
    assert!(load(&storage.conn, "first").unwrap().is_none());
}

#[test]
fn recognition_tracks_the_current_composite_even_when_the_original_hash_is_unchanged() {
    use crate::storage::{annotations::Annotation, test_support::annotation_body};
    let db = memory();
    let id = "photo";
    let mut item = image(id, 1);
    item.content = crate::qr::tests::qr_png("original", false);
    db.insert(&item, 10).unwrap();
    let load_current = || load(&db.conn, id).unwrap().unwrap();
    let original = load_current();
    let result = Recognition::new(&[ImageTextLine {
        text: "caption".into(),
        segments: vec![],
    }])
    .unwrap();
    let save = |pending: &Image| result.save(&db.conn, id, pending).unwrap();
    let edit = |color| {
        let pixels = image::RgbaImage::from_pixel(3, 2, image::Rgba(color));
        let annotation = Annotation::decode(annotation_body("{}", &pixels)).unwrap();
        db.update_annotation(id, Some(&annotation)).unwrap();
        let pending = load_current();
        assert_eq!(
            crate::output::png(&pending.item).unwrap().as_ref(),
            annotation.png.as_slice()
        );
        pending
    };
    let first = edit([255, 0, 0, 255]);
    assert!(!save(&original));
    let second = edit([0, 0, 0, 255]);
    assert!(!save(&first));
    assert!(save(&second));
    assert_eq!(db.search_clip_previews("caption").unwrap().len(), 1);
    db.update_annotation(id, None).unwrap();
    assert!(!save(&second));
    assert!(db.search_clip_previews("caption").unwrap().is_empty());
    assert!(db
        .get_preview_by_id(id)
        .unwrap()
        .unwrap()
        .thumbnail
        .is_some());
    assert!(save(&load_current()));
}

#[test]
fn image_search_returns_one_line_and_never_indexes_pinyin_or_exports_text() {
    let mut storage = memory();
    storage.insert(&image("photo", 1), 100).unwrap();
    assert!(storage
        .get_detail("photo")
        .unwrap()
        .unwrap()
        .image_text
        .is_empty());
    let pending = load(&storage.conn, "photo").unwrap().unwrap();
    let lines: Vec<_> = ["第一行", "报 价 Ｄenied", "最后一行"]
        .into_iter()
        .map(|s| {
            layout::line(s, |_| {
                Ok(layout::Rect {
                    x: 0.,
                    y: 0.,
                    width: 1.,
                    height: 0.1,
                })
            })
            .unwrap()
        })
        .collect();
    let result = Recognition::new(&lines).unwrap();
    assert!(result.save(&storage.conn, "photo", &pending).unwrap());
    assert_eq!(storage.search_clip_previews("denied").unwrap().len(), 1);
    storage
        .set_clip_label("photo", Some("合同".into()))
        .unwrap();
    let detail = storage.get_detail("photo").unwrap().unwrap();
    assert_eq!(detail.image_text[1].segments[2].start, 3);
    let found = storage
        .search_clip_previews("camera 合同 denied 第")
        .unwrap();
    assert_eq!(found.len(), 1);
    let marks = found[0].highlights.as_ref().unwrap();
    assert_eq!(marks.image_excerpt.as_deref(), Some("报价 Ｄenied"));
    assert_eq!(marks.title, [(3, 9)]);
    let preview = storage
        .get_preview_highlights("photo", "camera 合同 denied 第")
        .unwrap();
    assert_eq!(preview.image_ranges, [(0, 1), (7, 13)]);
    let mixed = storage.search_clip_previews("报价denied").unwrap();
    let marks = mixed[0].highlights.as_ref().unwrap();
    assert_eq!(marks.title, [(0, 9)]);
    let preview = storage
        .get_preview_highlights("photo", "报价denied")
        .unwrap();
    assert_eq!(preview.image_ranges, [(4, 13)]);
    assert_eq!(storage.search_clip_previews("报价").unwrap().len(), 1);
    assert!(storage.search_clip_previews("baojia").unwrap().is_empty());
    assert!(storage.search_clip_previews("camera").unwrap()[0]
        .highlights
        .as_ref()
        .unwrap()
        .image_excerpt
        .is_none());
    let exported = serde_json::to_string(&storage.export_pinned().unwrap()).unwrap();
    assert!(!exported.contains("报价"));
    storage.delete("photo").unwrap();
    for sql in [
        "SELECT count(*) FROM image_text",
        "SELECT count(*) FROM clips_fts WHERE clips_fts MATCH 'denied'",
    ] {
        assert_eq!(
            storage
                .conn
                .query_row(sql, [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn system_recognizes_mixed_language_fixture() {
    let lines = platform::recognize(include_bytes!("../../../tests/fixtures/ocr.png")).unwrap();
    let english = lines
        .iter()
        .find(|line| line.text.to_ascii_uppercase().contains("SAMPLE"))
        .expect("System OCR did not recognize the English sample");
    assert!(english
        .segments
        .iter()
        .any(|segment| segment.end - segment.start == 6));
    #[cfg(target_os = "macos")]
    assert!(lines.iter().any(|line| line.text.contains("中文")));
    for line in lines {
        for segment in line.segments {
            assert!(segment.end <= line.text.encode_utf16().count());
            assert!(segment.x >= 0. && segment.y >= 0.);
            assert!(segment.width > 0. && segment.height > 0.);
            assert!(segment.x + segment.width <= 1. && segment.y + segment.height <= 1.);
        }
    }
}
