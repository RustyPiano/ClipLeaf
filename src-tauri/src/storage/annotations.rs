use super::{io_to_rusqlite_error, png_data_url, string_to_rusqlite_error, ClipStorage};
use crate::clipboard::{encode_png, image_thumbnail};
use image::{DynamicImage, RgbaImage};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone)]
pub(crate) struct Annotation {
    pub revision: String,
    document: String,
    pub png: Vec<u8>,
    pub thumbnail: Vec<u8>,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnnotationSource {
    pub original: String,
    pub document: Option<String>,
    pub synced: bool,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnnotationUpdate {
    pub image_version: String,
    pub content_bytes: usize,
    pub has_annotation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub image_height: Option<u32>,
}

impl Annotation {
    pub(crate) fn decode(mut body: Vec<u8>) -> Result<Self, String> {
        let (header, payload) = body
            .split_at_checked(12)
            .ok_or("Missing annotation header")?;
        let number =
            |offset: usize| u32::from_be_bytes(header[offset..offset + 4].try_into().unwrap());
        let (length, width, height) = (number(0) as usize, number(4), number(8));
        crate::output::check_size((width, height))?;
        let (json, pixels) = payload
            .split_at_checked(length)
            .ok_or("Invalid document length")?;
        if pixels.len() != width as usize * height as usize * 4 {
            return Err("Invalid pixel length".into());
        }
        let document = std::str::from_utf8(json)
            .map_err(|e| e.to_string())?
            .to_owned();
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&document)
            .map_err(|e| e.to_string())?;
        body.drain(..12 + length);
        let rgba = RgbaImage::from_raw(width, height, body).ok_or("Invalid image dimensions")?;
        let image = DynamicImage::ImageRgba8(rgba);
        let png = encode_png(&image)?;
        let thumbnail = image_thumbnail(&image, &png)?;
        Ok(Self {
            revision: uuid::Uuid::new_v4().to_string(),
            document,
            png,
            thumbnail,
        })
    }

    pub(super) fn load(db: &Connection, id: &str) -> rusqlite::Result<Option<Self>> {
        db.query_row(
            "SELECT revision,document,png,preview FROM annotations WHERE clip_id=?1",
            [id],
            |row| {
                Ok(Self {
                    revision: row.get(0)?,
                    document: row.get(1)?,
                    png: row.get(2)?,
                    thumbnail: row.get(3)?,
                })
            },
        )
        .optional()
    }

    pub(super) fn write(&self, db: &Connection, id: &str) -> rusqlite::Result<()> {
        db.execute(
            "INSERT OR REPLACE INTO annotations(clip_id,revision,document,png,preview)
             VALUES(?1,?2,?3,?4,?5)",
            params![id, self.revision, self.document, self.png, self.thumbnail],
        )?;
        Ok(())
    }
}

impl ClipStorage {
    pub(crate) fn annotation_source(&self, id: &str) -> Result<AnnotationSource, String> {
        let (content, document): (Vec<u8>, Option<String>) = self
            .conn
            .query_row(
                "SELECT content,document FROM clips LEFT JOIN annotations ON clip_id=id
                 WHERE id=?1 AND content_type='image'",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        crate::output::dimensions(&content)?;
        Ok(AnnotationSource {
            original: png_data_url(&content),
            synced: self.shares_clip(id).map_err(|e| e.to_string())?,
            document,
        })
    }

    pub(crate) fn update_annotation(
        &self,
        id: &str,
        annotation: Option<&Annotation>,
    ) -> rusqlite::Result<AnnotationUpdate> {
        let tx = self.conn.unchecked_transaction()?;
        let has_thumbnail: bool = tx.query_row(
            "SELECT coalesce(length(thumbnail),0)>0 FROM clips WHERE id=?1 AND content_type='image'",
            [id],
            |row| row.get(0),
        )?;
        let changed = if let Some(annotation) = annotation {
            annotation.write(&tx, id)?;
            true
        } else {
            tx.execute("DELETE FROM annotations WHERE clip_id=?1", [id])? != 0
        };
        if changed {
            tx.execute("DELETE FROM image_qr WHERE clip_id=?1", [id])?;
            tx.execute("DELETE FROM image_text WHERE clip_id=?1", [id])?;
            Self::sync_fts_for_clip_id_with_conn(&tx, id)?;
        }
        let preview = self
            .get_preview_by_id(id)?
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if annotation.is_none() && !has_thumbnail {
            let item = self
                .get_by_id(id)?
                .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            let png = crate::output::png(&item).map_err(string_to_rusqlite_error)?;
            let image = image::load_from_memory(&png)
                .map_err(|e| string_to_rusqlite_error(e.to_string()))?;
            let bytes = image_thumbnail(&image, &png).map_err(string_to_rusqlite_error)?;
            tx.execute(
                "UPDATE clips SET thumbnail=?2 WHERE id=?1",
                params![id, bytes],
            )?;
        }
        if changed {
            self.remove_image_outputs(id)
                .map_err(io_to_rusqlite_error)?;
        }
        tx.commit()?;
        Ok(AnnotationUpdate {
            image_version: preview.image_version.unwrap(),
            content_bytes: preview.content_bytes,
            has_annotation: preview.has_annotation,
            image_width: preview.image_width,
            image_height: preview.image_height,
        })
    }

    pub(crate) fn check_annotation(&self, item: &super::ClipItem) -> Result<(), String> {
        let revision = item.annotation.as_ref().map(|a| a.revision.as_str());
        let current: bool = self
            .conn
            .query_row(
                "SELECT (SELECT revision FROM annotations WHERE clip_id=?1) IS ?2",
                params![item.id, revision],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !current {
            return Err("Image changed".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{test_support::*, ContentType};

    const DOC: &str = r#"{ "shapes":[], "crop":{"x":0,"y":0,"width":2,"height":1} }"#;

    fn annotated() -> (ClipStorage, Vec<u8>) {
        let db = memory();
        let pixels = DynamicImage::new_rgba8(3, 1);
        let mut item = test_item("image", &encode_png(&pixels).unwrap(), 1, false, None);
        item.content_type = ContentType::Image;
        item.thumbnail = Some(item.content.clone());
        db.insert(&item, 10).unwrap();
        let body = annotation_body(DOC, &RgbaImage::new(2, 1));
        db.update_annotation("image", Some(&Annotation::decode(body.clone()).unwrap()))
            .unwrap();
        (db, body)
    }

    #[test]
    fn recopy_keeps_annotation_and_undo_restores_it_with_the_original() {
        let (mut db, _) = annotated();
        let mut copy = db.read_item("image", true).unwrap().unwrap();
        copy.id = "second".into();
        copy.timestamp = 2.;
        copy.copied_at = Some(2.);
        assert_eq!(db.insert(&copy, 10).unwrap().0.as_deref(), Some("image"));
        let before = db.get_by_id("image").unwrap().unwrap();
        let preview = db.get_preview_by_id("image").unwrap().unwrap();
        assert!(preview.has_annotation);
        db.delete("image").unwrap();
        assert!(Annotation::load(&db.conn, "image").unwrap().is_none());
        db.undo_delete("image", 10).unwrap();
        let restored = db.get_by_id("image").unwrap().unwrap();
        assert_eq!(restored.content, copy.content);
        assert_eq!(
            db.annotation_source("image").unwrap().document.as_deref(),
            Some(DOC)
        );
        assert_eq!(
            crate::output::png(&restored).unwrap(),
            crate::output::png(&before).unwrap()
        );
        assert_eq!(
            db.get_preview_by_id("image")
                .unwrap()
                .unwrap()
                .image_version,
            preview.image_version
        );
        db.clear_non_pinned().unwrap();
        assert!(Annotation::load(&db.conn, "image").unwrap().is_none());
    }

    #[test]
    fn invalid_headers_and_payloads_leave_the_saved_image_and_index_untouched() {
        let (db, body) = annotated();
        seed_image_text(&db, "image");
        let before = db.get_by_id("image").unwrap().unwrap();
        let mut cases = vec![body[..11].to_vec(), body[..body.len() - 1].to_vec()];
        for (offset, value) in [(0, u32::MAX), (0, 0), (4, 0), (8, 2), (4, u32::MAX)] {
            let mut bad = body.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
            cases.push(bad);
        }
        cases.push(annotation_body("{", &RgbaImage::new(2, 1)));
        for bad in cases {
            let result = Annotation::decode(bad).and_then(|a| {
                db.update_annotation("image", Some(&a))
                    .map_err(|e| e.to_string())
            });
            assert!(result.is_err());
            db.check_annotation(&before).unwrap();
            assert_eq!(
                db.annotation_source("image").unwrap().document.as_deref(),
                Some(DOC)
            );
            assert_eq!(image_text_counts(&db, "image"), (1, 1));
        }
    }

    #[test]
    fn replacing_or_evicting_the_image_clears_the_annotation() {
        let (db, _) = annotated();
        db.conn
            .execute(
                "UPDATE clips SET content=x'00',content_hash='changed' WHERE id='image'",
                [],
            )
            .unwrap();
        assert!(Annotation::load(&db.conn, "image").unwrap().is_none());
        let (db, _) = annotated();
        db.insert(&test_item("next", b"new", 2, false, None), 1)
            .unwrap();
        assert!(Annotation::load(&db.conn, "image").unwrap().is_none());
    }

    #[test]
    fn undo_keeps_a_recopy_annotated_after_deletion() {
        let (mut db, body) = annotated();
        db.update_annotation("image", None).unwrap();
        let mut copy = db.read_item("image", true).unwrap().unwrap();
        db.delete("image").unwrap();
        copy.id = "second".into();
        db.insert(&copy, 10).unwrap();
        db.update_annotation("second", Some(&Annotation::decode(body).unwrap()))
            .unwrap();
        assert_eq!(db.undo_delete("image", 10).unwrap(), None);
        assert!(db.annotation_source("image").unwrap().document.is_none());
        assert_eq!(
            db.annotation_source("second").unwrap().document.as_deref(),
            Some(DOC)
        );
    }
}
