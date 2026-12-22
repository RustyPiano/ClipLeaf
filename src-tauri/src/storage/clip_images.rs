use super::{query::IMAGE_LIMIT, received::valid_id, schema::create_output_view, ClipStorage};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::sync::Mutex;
use tauri::http::{header, Method, Request, Response, StatusCode};

pub(crate) struct ImageReader {
    pub(crate) connection: Mutex<Connection>,
}

impl ImageReader {
    pub(crate) fn replace(&self, connection: Connection) {
        *self.connection.lock().unwrap() = connection;
    }
}

impl From<Connection> for ImageReader {
    fn from(connection: Connection) -> Self {
        Self {
            connection: Mutex::new(connection),
        }
    }
}

impl ClipStorage {
    pub(crate) fn open_output_reader(&self) -> rusqlite::Result<Connection> {
        let path = self.conn.path().ok_or(rusqlite::Error::InvalidQuery)?;
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        create_output_view(&conn)?;
        Ok(conn)
    }
}

fn response(status: StatusCode, mime: &str, bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_TYPE, mime)
        .body(bytes)
        .unwrap()
}

fn error(status: StatusCode) -> Response<Vec<u8>> {
    response(status, "text/plain", Vec::new())
}

pub(crate) fn serve(
    reader: Option<&ImageReader>,
    label: &str,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let Some(reader) = reader.filter(|_| matches!(label, "main" | "settings" | "sequence")) else {
        return error(StatusCode::NOT_FOUND);
    };
    if request.method() != Method::GET {
        let mut denied = error(StatusCode::METHOD_NOT_ALLOWED);
        denied
            .headers_mut()
            .insert(header::ALLOW, "GET".parse().unwrap());
        return denied;
    }
    let Some((kind, id)) = request
        .uri()
        .path()
        .strip_prefix('/')
        .and_then(|path| path.split_once('/'))
    else {
        return error(StatusCode::NOT_FOUND);
    };
    if !valid_id(id) || !matches!(kind, "thumb" | "image") {
        return error(StatusCode::NOT_FOUND);
    }

    let result = reader
        .connection
        .lock()
        .unwrap()
        .query_row(
            "SELECT CASE WHEN ?2 THEN output_thumbnail
                     WHEN output_size <= ?3 THEN output_image END,
                NOT ?2 AND output_size > ?3
         FROM clip_outputs WHERE id=?1 AND content_type='image'",
            params![id, kind == "thumb", IMAGE_LIMIT],
            |row| Ok((row.get::<_, Option<Vec<u8>>>(0)?, row.get::<_, bool>(1)?)),
        )
        .optional();
    match result {
        Ok(Some((_, true))) => error(StatusCode::PAYLOAD_TOO_LARGE),
        Ok(Some((Some(bytes), false))) => match image::guess_format(&bytes) {
            Ok(image::ImageFormat::Png) => response(StatusCode::OK, "image/png", bytes),
            Ok(image::ImageFormat::Jpeg) => response(StatusCode::OK, "image/jpeg", bytes),
            _ => error(StatusCode::NOT_FOUND),
        },
        Ok(_) => error(StatusCode::NOT_FOUND),
        Err(e) => {
            log::error!("Failed to read clipboard image: {e}");
            error(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{
        annotations::Annotation, test_support::*, ClipItem, ContentType, FrontendClipItem,
    };
    use uuid::Uuid;

    fn request(path: &str) -> Request<Vec<u8>> {
        Request::get(path).body(Vec::new()).unwrap()
    }

    #[test]
    fn protocol_tracks_annotations_and_restoration_on_a_separate_connection() {
        let path = temp_db_path("clip_images");
        let storage = ClipStorage::new(&path).unwrap();
        let reader = ImageReader::from(storage.open_output_reader().unwrap());
        assert!(reader
            .connection
            .lock()
            .unwrap()
            .is_readonly(rusqlite::MAIN_DB)
            .unwrap());
        let id = Uuid::new_v4().to_string();
        let original = crate::qr::tests::qr_png("original", false);
        let thumb = crate::qr::tests::qr_png("thumbnail", false);
        let item = ClipItem {
            content_type: ContentType::Image,
            thumbnail: Some(thumb.clone()),
            label: Some("photo".into()),
            ..test_item(&id, &original, 1, false, None)
        };
        storage.insert(&item, 10).unwrap();
        let check = |image: &[u8], thumbnail: &[u8]| {
            let detail = storage.get_detail(&id).unwrap().unwrap();
            let version = detail.image_version.as_deref().unwrap();
            for preview in [
                storage.get_recent_clip_previews(1).unwrap().remove(0),
                storage.search_clip_previews("photo").unwrap().remove(0),
            ] {
                let clip = FrontendClipItem::from_preview(preview);
                assert!(clip.content.is_empty());
                assert_eq!(clip.image_version.as_deref(), Some(version));
                assert!(!serde_json::to_string(&clip).unwrap().contains("base64"));
            }
            assert!(!serde_json::to_string(&detail).unwrap().contains("base64"));
            for (kind, expected) in [("thumb", thumbnail), ("image", image)] {
                let url = format!("clip://localhost/{kind}/{id}?v={version}");
                let result = serve(Some(&reader), "main", &request(&url));
                assert_eq!(result.status(), StatusCode::OK);
                assert_eq!(result.headers()[header::CACHE_CONTROL], "no-store");
                assert_eq!(result.headers()[header::CONTENT_TYPE], "image/png");
                assert_eq!(result.body().as_slice(), expected);
            }
            version.to_owned()
        };
        let first = check(&original, &thumb);
        let annotation =
            Annotation::decode(annotation_body("{}", &image::RgbaImage::new(320, 100))).unwrap();
        let saved = storage.update_annotation(&id, Some(&annotation)).unwrap();
        assert_ne!(saved.image_version, first);
        assert_eq!(
            check(&annotation.png, &annotation.thumbnail),
            saved.image_version
        );
        let restored = storage.update_annotation(&id, None).unwrap();
        assert_eq!(restored.image_version, first);
        assert_eq!(check(&original, &thumb), first);
        let replacement = crate::qr::tests::qr_png("replacement", false);
        storage
            .conn
            .execute(
                "UPDATE clips SET content=?1,thumbnail=?1,content_hash=?2 WHERE id=?3",
                params![replacement, crate::storage::hash_bytes(&replacement), id],
            )
            .unwrap();
        assert_ne!(check(&replacement, &replacement), first);
        drop(reader);
        drop(storage);
        cleanup_db(&path);
    }

    #[test]
    fn switching_databases_releases_the_old_file_and_reads_the_new_image() {
        let first_path = temp_db_path("first_image");
        let second_path = temp_db_path("second_image");
        let first = ClipStorage::new(&first_path).unwrap();
        let second = ClipStorage::new(&second_path).unwrap();
        let reader = ImageReader::from(first.open_output_reader().unwrap());
        let id = Uuid::new_v4().to_string();
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let item = ClipItem {
            content_type: ContentType::Image,
            ..test_item(&id, jpeg.get_ref(), 1, false, None)
        };
        second.insert(&item, 10).unwrap();
        let get = request(&format!("/image/{id}"));
        assert_eq!(
            serve(Some(&reader), "settings", &get).status(),
            StatusCode::NOT_FOUND
        );
        reader.replace(second.open_output_reader().unwrap());
        drop(first);
        std::fs::remove_file(&first_path).unwrap();
        let result = serve(Some(&reader), "settings", &get);
        assert_eq!(result.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(result.body(), jpeg.get_ref());
        drop(reader);
        drop(second);
        cleanup_db(&first_path);
        cleanup_db(&second_path);
    }

    #[test]
    fn rejects_invalid_requests_and_limits_full_images_only() {
        let storage = memory();
        let id = Uuid::new_v4().to_string();
        let text = Uuid::new_v4().to_string();
        let png = crate::qr::tests::qr_png("thumb", false);
        storage
            .insert(&test_item(&text, b"text", 1, false, None), 10)
            .unwrap();
        for key in [id.as_str(), "bad"] {
            let item = ClipItem {
                content_type: ContentType::Image,
                thumbnail: Some(png.clone()),
                ..test_item(key, &crate::qr::tests::qr_png(key, false), 2, false, None)
            };
            storage.insert(&item, 10).unwrap();
        }
        storage
            .conn
            .execute(
                "UPDATE clips SET content=zeroblob(?1) WHERE id=?2",
                params![IMAGE_LIMIT + 1, id],
            )
            .unwrap();
        let reader = ImageReader::from(storage.conn);
        let fetch = |path: &str| serve(Some(&reader), "sequence", &request(path));
        for path in [
            "/image/bad".into(),
            "/thumb/".into(),
            format!("/image/{id}/extra"),
            format!("/image/{}", Uuid::new_v4()),
            format!("/thumb/{text}"),
            format!("/image/{text}"),
            format!("/file/{id}"),
        ] {
            assert_eq!(fetch(&path).status(), StatusCode::NOT_FOUND);
        }
        let url = format!("http://clip.localhost/thumb/{id}");
        assert_eq!(fetch(&url).body(), &png);
        let oversized = fetch(&format!("/image/{id}"));
        assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert!(oversized.body().is_empty());
        assert_eq!(
            serve(Some(&reader), "other", &request(&url)).status(),
            StatusCode::NOT_FOUND
        );
        let post = Request::post(url).body(Vec::new()).unwrap();
        assert_eq!(
            serve(Some(&reader), "settings", &post).status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
    }
}
