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

    pub(crate) fn image_qr_state(&self, id: &str) -> Result<Option<super::ImageQrState>, String> {
        let exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM clips WHERE id=?1 AND content_type='image')",
                [id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !exists {
            return Ok(None);
        }
        let qr = self.qr_result(id).map_err(|e| e.to_string())?;
        Ok(Some(match qr {
            None => super::ImageQrState {
                qr_text: None,
                qr_unreadable: false,
                qr_pending: true,
            },
            Some(result) => super::ImageQrState {
                qr_text: result.body,
                qr_unreadable: result.unreadable,
                qr_pending: false,
            },
        }))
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
        let result = output::png(&image.item).and_then(|png| qr::decode(&png));
        let db = storage.lock().unwrap();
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
        if saved == 0 {
            return if background {
                Ok(false)
            } else {
                Err("Image changed".into())
            };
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
        annotations::Annotation,
        image_queue::{backlog, QrMessage, Queue},
        test_support::*,
        ContentType,
    };

    #[test]
    fn captures_and_edits_queue_the_composite_and_cache_even_negative_results() {
        let db = memory();
        let (sender, receiver) = std::sync::mpsc::channel();
        Queue::qr(sender).attach(&db).unwrap();
        let id = "image";
        let mut item = test_item(id, &qr::tests::qr_png("original", false), 1, false, None);
        item.content_type = ContentType::Image;
        db.insert(&item, 10).unwrap();
        let storage = Mutex::new(db);
        let process = || {
            assert_eq!(receiver.try_recv().unwrap(), QrMessage::New(id.into()));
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
        let preview = storage
            .lock()
            .unwrap()
            .get_preview_by_id(id)
            .unwrap()
            .unwrap();
        assert_eq!(preview.has_qr, Some(false));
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
        assert_eq!(
            ClipStorage::decode_qr(&storage, "old").unwrap().as_deref(),
            Some("link")
        );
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

    #[test]
    fn unscanned_image_detail_is_immediate_and_old_images_enter_backlog() {
        let db = memory();
        let dimensions = image::load_from_memory(&qr::tests::qr_png("newer", false)).unwrap();
        let expected = (Some(dimensions.width()), Some(dimensions.height()));
        for (id, time) in [("older", 1), ("newer", 2)] {
            let mut item = test_item(id, &qr::tests::qr_png(id, false), time, false, None);
            item.content_type = ContentType::Image;
            db.insert(&item, 10).unwrap();
        }
        let detail = db.get_detail("newer").unwrap().unwrap();
        assert!(detail.image_version.is_some());
        assert!(detail.qr_text.is_none());
        assert!(detail.qr_pending);
        assert_eq!((detail.image_width, detail.image_height), expected);
        let queued = backlog(&db.conn, "image_qr").unwrap();
        assert_eq!(queued.into_iter().collect::<Vec<_>>(), ["newer", "older"]);
        let storage = Mutex::new(db);
        ClipStorage::decode_qr(&storage, "newer").unwrap();
        let has_qr = |id| {
            let item = storage.lock().unwrap().get_preview_by_id(id).unwrap();
            item.unwrap().has_qr
        };
        assert_eq!(has_qr("newer"), Some(true));
        assert_eq!(has_qr("older"), None);
        let remaining = backlog(&storage.lock().unwrap().conn, "image_qr").unwrap();
        assert_eq!(remaining.into_iter().collect::<Vec<_>>(), ["older"]);
    }
}
