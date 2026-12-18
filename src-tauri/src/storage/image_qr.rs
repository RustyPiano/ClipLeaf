use super::{image_queue::Image, ClipStorage};
use crate::{output, qr};
use rusqlite::{params, OptionalExtension};
use std::sync::Mutex;

pub(super) struct QrResult {
    pub body: Option<String>,
    pub unreadable: bool,
}

impl ClipStorage {
    pub(super) fn qr_result(&self, id: &str) -> rusqlite::Result<Option<QrResult>> {
        self.conn
            .query_row(
                "SELECT body,unreadable FROM image_qr WHERE clip_id=?1",
                [id],
                |row| {
                    Ok(QrResult {
                        body: row.get(0)?,
                        unreadable: row.get(1)?,
                    })
                },
            )
            .optional()
    }

    pub(crate) fn needs_qr(&self, id: &str) -> Result<bool, String> {
        if self.scanning_qr.as_deref() == Some(id) {
            return Ok(false);
        }
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM clip_outputs WHERE id=?1 AND content_type='image' AND output_size<=?2
             AND NOT EXISTS (SELECT 1 FROM image_qr WHERE clip_id=?1))",
                params![id, super::query::IMAGE_LIMIT],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())
    }

    pub(crate) fn scan_qr(
        storage: &Mutex<Self>,
        id: &str,
        background: bool,
    ) -> Result<bool, String> {
        static SCANNER: Mutex<()> = Mutex::new(());
        let _scanner = SCANNER.lock().unwrap();
        let Some(image) = Self::read(storage, |db| Image::load(&db.conn, id, "image_qr"))
            .map_err(|e| e.to_string())?
        else {
            return Ok(false);
        };
        if background {
            storage.lock().unwrap().scanning_qr = Some(id.to_owned());
        }
        let result = output::png(&image.item).and_then(|png| qr::decode(&png));
        let mut db = storage.lock().unwrap();
        db.scanning_qr = None;
        let (body, unreadable) = match result {
            Ok(text) => (text, false),
            Err(e) if e == qr::UNREADABLE => (None, true),
            Err(e) => return Err(e),
        };
        let saved = db
            .conn
            .execute(
                "INSERT INTO image_qr(clip_id,body,unreadable)
             SELECT id,?2,?3 FROM clips WHERE id=?1 AND content_type='image' AND content_hash IS ?4
             AND (?5 IS NULL OR content=?5)
             AND (SELECT revision FROM annotations WHERE clip_id=?1) IS ?6",
                params![
                    id,
                    body,
                    unreadable,
                    image.hash,
                    image.unhashed_content(),
                    image.revision()
                ],
            )
            .map_err(|e| e.to_string())?;
        if saved == 0 && !background {
            return Err("Image changed".into());
        }
        Ok(true)
    }

    pub(crate) fn decode_qr(storage: &Mutex<Self>, id: &str) -> Result<Option<String>, String> {
        let cached = || {
            storage
                .lock()
                .unwrap()
                .qr_result(id)
                .map_err(|e| e.to_string())
        };
        let result = match cached()? {
            Some(result) => result,
            None => {
                Self::scan_qr(storage, id, false)?;
                cached()?.ok_or("Image not found")?
            }
        };
        if result.unreadable {
            return Err(qr::UNREADABLE.into());
        }
        Ok(result.body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{
        annotations::Annotation, image_queue::Queue, test_support::*, ContentType,
    };

    #[test]
    fn captures_and_edits_queue_the_composite_and_cache_even_negative_results() {
        let db = memory();
        let (sender, receiver) = std::sync::mpsc::channel();
        Queue(vec![sender]).attach(&db).unwrap();
        let id = "image";
        let mut item = test_item(id, &qr::tests::qr_png("original", false), 1, false, None);
        item.content_type = ContentType::Image;
        db.insert(&item, 10).unwrap();
        let storage = Mutex::new(db);
        let process = || {
            assert_eq!(receiver.try_recv().unwrap(), id);
            assert!(ClipStorage::scan_qr(&storage, id, true).unwrap());
            assert!(!ClipStorage::scan_qr(&storage, id, true).unwrap());
            storage.lock().unwrap().get_detail(id).unwrap().unwrap()
        };
        assert_eq!(process().qr_text.as_deref(), Some("original"));
        let pixels = image::RgbaImage::new(128, 128);
        let mask = Annotation::decode(annotation_body("{}", &pixels)).unwrap();
        storage
            .lock()
            .unwrap()
            .update_annotation(id, Some(&mask))
            .unwrap();
        let masked = process();
        assert!(masked.qr_text.is_none() && !masked.qr_unreadable && !masked.qr_pending);
        storage.lock().unwrap().update_annotation(id, None).unwrap();
        assert_eq!(process().qr_text.as_deref(), Some("original"));
        storage.lock().unwrap().delete(id).unwrap();
        assert!(storage.lock().unwrap().qr_result(id).unwrap().is_none());
    }

    #[test]
    fn old_images_are_scanned_once_and_unreadable_codes_remain_errors() {
        let db = memory();
        let mut item = test_item("old", &qr::tests::qr_png("link", true), 1, false, None);
        item.content_type = ContentType::Image;
        db.insert(&item, 10).unwrap();
        let storage = Mutex::new(db);
        assert!(storage.lock().unwrap().needs_qr("old").unwrap());
        assert_eq!(
            ClipStorage::decode_qr(&storage, "old").unwrap().as_deref(),
            Some("link")
        );
        assert!(!storage.lock().unwrap().needs_qr("old").unwrap());
        storage
            .lock()
            .unwrap()
            .conn
            .execute("UPDATE image_qr SET body=NULL,unreadable=1", [])
            .unwrap();
        assert_eq!(
            ClipStorage::decode_qr(&storage, "old").unwrap_err(),
            qr::UNREADABLE
        );
        assert!(
            storage
                .lock()
                .unwrap()
                .get_detail("old")
                .unwrap()
                .unwrap()
                .qr_unreadable
        );
    }
}
