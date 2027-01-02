use super::content::{item, outgoing, Header, Incoming, Kind, Source, MAX_FILE, MAX_TEXT};
use super::*;
use crate::storage::{self, annotations::Annotation, test_support, ContentType};
use serde_json::json;
use std::{
    fs,
    io::{self, BufRead, Write},
    path::Path,
};

pub(super) fn history(dir: &Path) -> History {
    History {
        db: Arc::new(Mutex::new(test_support::memory())),
        downloads: Some(dir.to_owned()),
        app: None,
    }
}

fn hello(secret: &str, resume: bool) -> Hello {
    Hello {
        phone: "iPhone".into(),
        secret: secret.into(),
        resume,
    }
}

#[test]
fn compact_invite_and_version_errors() {
    let id = iroh::SecretKey::from_bytes(&[42; 32]).public();
    let relay = "https://relay.example.com/path/";
    let hash = Invite::encode(id, relay, &[7; 16]);
    assert!(hash.len() <= 110);
    let invite = Invite::parse(&hash).unwrap();
    assert_eq!(invite.id, id);
    assert_eq!(invite.relay.as_str(), relay);
    assert_eq!(invite.token, BASE64URL_NOPAD.encode(&[7; 16]));
    for bad in ["", "!", "AQ", "AA=", "AAAA", "Ag"] {
        assert_eq!(Invite::parse(bad).unwrap_err(), "invalid");
    }
    for (version, reason) in [(0, "update-computer"), (2, "reload")] {
        let mut data = BASE64URL_NOPAD.decode(hash.as_bytes()).unwrap();
        data[0] = version;
        assert_eq!(
            Invite::parse(&BASE64URL_NOPAD.encode(&data)).unwrap_err(),
            reason
        );
    }
    assert!(Invite::parse(&Invite::encode(id, "http://example.com/", &[0; 16])).is_err());
}

#[test]
fn only_an_authenticated_resume_can_end_before_the_handshake_ack() {
    let welcome = Reply::Welcome {
        computer: "Office".into(),
        credential: "token".into(),
    };
    let closed = |code: u32| {
        Some(ConnectionError::ApplicationClosed(
            iroh::endpoint::ApplicationClose {
                error_code: code.into(),
                reason: Default::default(),
            },
        ))
    };
    assert!(ended_during_resume(false, &welcome, closed(ENDED)));
    assert!(!ended_during_resume(true, &welcome, closed(ENDED)));
    assert!(!ended_during_resume(false, &welcome, closed(0)));
    assert!(!ended_during_resume(
        false,
        &Reply::Refused("ended".into()),
        closed(ENDED)
    ));
}

#[test]
fn only_first_phone_gets_a_credential() {
    let mut gate = Gate::Waiting {
        token: "once".into(),
        url: "url".into(),
    };
    assert_eq!(
        gate.authenticate(hello("wrong", false)).unwrap_err(),
        "invalid"
    );
    assert_eq!(gate.authenticate(hello("once", true)).unwrap_err(), "ended");
    let mut bad = hello("once", false);
    bad.phone = "laptop".into();
    assert_eq!(gate.authenticate(bad).unwrap_err(), "invalid");
    let credential = gate.authenticate(hello("once", false)).unwrap();
    assert_eq!(gate.status("link", true).phone.as_deref(), Some("iPhone"));
    let offline = gate.status("link", false);
    assert!(offline.url.is_none());
    assert!(offline.state == PhoneState::Reconnecting);
    assert_eq!(offline.session_id.as_deref(), Some("link"));
    assert_eq!(gate.authenticate(hello("once", false)).unwrap_err(), "used");
    assert_eq!(gate.authenticate(hello("once", true)).unwrap_err(), "ended");
    assert_eq!(
        gate.authenticate(hello(&credential, true)).unwrap(),
        credential
    );
    for reason in ["expired", "ended"] {
        let mut closed = Gate::Closed(reason);
        assert_eq!(
            closed.authenticate(hello(&credential, true)).unwrap_err(),
            reason
        );
        assert_eq!(
            closed.authenticate(hello("once", false)).unwrap_err(),
            "used"
        );
    }
}

pub(super) fn header(kind: Kind, name: &str, size: u64) -> Header {
    Header {
        id: "one".into(),
        name: name.into(),
        kind,
        size,
        mime: String::new(),
    }
}

fn receive(store: &History, kind: Kind, name: &str, data: &[u8]) -> Result<String> {
    let mut tmp = store.temporary(kind)?;
    match &mut tmp {
        Incoming::Text(text) => text.extend_from_slice(data),
        Incoming::Binary(file) => file.write_all(data)?,
    }
    store.receive(&header(kind, name, data.len() as u64), tmp, "Android")
}

#[test]
fn failed_history_write_removes_only_the_new_download() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = history(dir.path());
    let original = dir.path().join("notes.txt");
    fs::write(&original, b"original")?;
    let sql = |statement: &str| -> Result<()> {
        let db = store.db.lock().unwrap();
        let tx = db.read_transaction()?;
        tx.execute_batch(statement)?;
        tx.commit()?;
        Ok(())
    };
    sql("CREATE TEMP TRIGGER reject_file BEFORE INSERT ON clips BEGIN SELECT RAISE(ABORT, 'full'); END;")?;
    assert!(receive(&store, Kind::File, "notes.txt", b"new").is_err());
    assert_eq!(fs::read_dir(dir.path())?.count(), 1);
    assert_eq!(fs::read(&original)?, b"original");
    sql("DROP TRIGGER reject_file; DROP VIEW clip_outputs;")?;
    let id = receive(&store, Kind::File, "notes.txt", b"new")?;
    assert!(store.db.lock().unwrap().get_preview_by_id(&id).is_err());
    assert_eq!(fs::read(dir.path().join("notes (2).txt"))?, b"new");
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    Ok(())
}

#[test]
fn cleanup_preserves_a_replacement_at_the_download_path() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("notes.txt");
    let created = fs::File::create_new(&path)?;
    fs::rename(&path, dir.path().join("moved.txt"))?;
    fs::write(&path, b"replacement")?;
    content::remove_download(path.to_str().unwrap(), created)?;
    assert_eq!(fs::read(path)?, b"replacement");
    Ok(())
}

#[test]
fn history_downloads_and_output() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = history(dir.path());
    let id = receive(&store, Kind::Text, "", b"https://example.com/")?;
    let mut text = store.db.lock().unwrap().get_by_id(&id)?.unwrap();
    text.html = Some("<p>formatted</p>".into());
    store.db.lock().unwrap().insert(&text, 100)?;
    let mut output = crate::photos::FileOutput::new(dir.path().to_owned());
    let sent = outgoing(text, &output)?;
    assert!(matches!(&sent[0].source,Source::Bytes(b) if b==b"https://example.com/"));
    assert_eq!(
        receive(&store, Kind::Text, "", b"https://example.com/")?,
        id
    );
    assert!(store
        .db
        .lock()
        .unwrap()
        .get_by_id(&id)?
        .unwrap()
        .html
        .is_none());
    let pixels = image::RgbaImage::new(3, 3);
    let png = crate::clipboard::encode_png(&pixels.into()).unwrap();
    let image = receive(&store, Kind::Image, "one.png", &png)?;
    let annotation = Annotation::decode(test_support::annotation_body(
        "{}",
        &image::RgbaImage::new(2, 2),
    ))
    .unwrap();
    store
        .db
        .lock()
        .unwrap()
        .update_annotation(&image, Some(&annotation))?;
    let clip = store.db.lock().unwrap().get_by_id(&image)?.unwrap();
    assert_eq!(clip.content, png);
    assert!(
        matches!(&outgoing(clip, &output)?[0].source,Source::Bytes(data) if *data==annotation.png)
    );
    receive(&store, Kind::Image, "photo.heic", b"unknown")?;
    let file = receive(&store, Kind::File, "photo.heic", b"next")?;
    assert_eq!(fs::read(dir.path().join("photo.heic"))?, b"unknown");
    let saved = dir.path().join("photo (2).heic");
    assert_eq!(fs::read(&saved)?, b"next");
    let db = store.db.lock().unwrap();
    for received in [&id, &image, &file] {
        assert!(db.get_preview_by_id(received)?.unwrap().from_phone);
    }
    let preview = db.get_preview_by_id(&file)?.unwrap();
    assert!(preview.local_files);
    assert_eq!(preview.source_device.as_deref(), Some("Android"));
    drop(db);
    let folder = dir.path().to_str().unwrap().to_owned();
    let files = |paths: &[String]| {
        item(
            ContentType::Files,
            storage::encode_file_paths(paths).into_bytes(),
        )
    };
    let photo = dir.path().join("location.png");
    fs::write(&photo, png)?;
    let selected = files(&[photo.to_str().unwrap().into()]);
    output.without_location.insert(selected.id.clone());
    let mut current = Arc::new(output);
    let sending = current.clone();
    Arc::make_mut(&mut current)
        .without_location
        .remove(&selected.id);
    let private = outgoing(selected, &sending)?;
    assert!(
        matches!(&private[0].source, Source::File(path, _) if path != &photo && path.file_name() == photo.file_name())
    );
    let invalid = files(&[saved.to_str().unwrap().into()]);
    Arc::make_mut(&mut current)
        .without_location
        .insert(invalid.id.clone());
    assert!(outgoing(invalid, &current).is_err());
    assert!(outgoing(files(std::slice::from_ref(&folder)), &current).is_err());
    let list = outgoing(files(&[folder, saved.to_str().unwrap().into()]), &current)?;
    assert_eq!(list.len(), 1);
    assert!(matches!(&list[0].source,Source::File(path,_) if path==&saved));
    assert!(header(Kind::File, "../file", 1).validate().is_err());
    assert!(header(Kind::File, "file", MAX_FILE + 1).validate().is_err());
    assert!(header(Kind::Text, "", MAX_TEXT + 1).validate().is_err());
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn qr_uses_the_first_online_relay_without_waiting_for_slow_probes() -> Result<()> {
    let relays = crate::sync::phone_relays().map_err(anyhow::Error::msg)?;
    let start = tokio::time::Instant::now();
    let (_, primary) = first_online(|relay| {
        assert_eq!(relay, relays[0]);
        async { Ok(()) }
    })
    .await?;
    assert_eq!(primary, relays[0]);
    assert_eq!(start.elapsed(), Duration::ZERO);

    let (endpoint, chosen) = first_online(|relay| async {
        if relay != relays[2] {
            std::future::pending::<()>().await;
        }
        Ok(relay)
    })
    .await?;
    assert_eq!(endpoint, chosen);
    assert_eq!(chosen, relays[2]);
    assert_eq!(start.elapsed(), PRIMARY_RELAY_HEAD_START);
    assert!(first_online(|_| std::future::pending::<Result<()>>())
        .await
        .is_err());
    Ok(())
}

#[tokio::test]
#[ignore]
async fn phone_test_host() -> Result<()> {
    let root = std::env::var("PHONE_DOWNLOADS")?;
    let store = history(Path::new(&root));
    let output = Arc::new(crate::photos::FileOutput::new(root.into()));
    let server = Server::start(store, "Phone Test Computer".into()).await?;
    println!("host {}", json!({"url":server.status().url}));
    let (tx, mut commands) = tokio::sync::mpsc::channel(8);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    while let Some(command) = commands.recv().await {
        let command = command?;
        if command == "disconnect" {
            server.stop(ENDED, false);
            println!("host {}", json!({"ended":true}));
        } else if command == "history" {
            let db = server.transfers.history.db.lock().unwrap();
            let mut rows = vec![];
            for preview in db.get_recent_clip_previews(20)? {
                let clip = db.get_by_id(&preview.id)?.unwrap();
                let bytes = if clip.content_type == ContentType::Files {
                    let paths = storage::split_file_paths(std::str::from_utf8(&clip.content)?);
                    fs::read(&paths[0])?
                } else {
                    clip.content
                };
                rows.push(json!({"id":preview.id,"kind":preview.content_type,"phone":preview.source_device,"hash":storage::hash_bytes(&bytes)}));
            }
            println!("host {}", json!({"history":rows}));
        } else if let Some(id) = command.strip_prefix("send ") {
            server.send(id.to_owned(), output.clone()).await?;
            println!("host {}", json!({"sent":id}));
        } else {
            bail!("Unexpected test command");
        }
    }
    server.stop(ENDED, false);
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn pocket_send_filters_directories_and_checks_limits() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("note.txt");
    fs::write(&path, "note")?;
    let folder = dir.path().to_str().unwrap().to_owned();
    let file = path.to_str().unwrap().to_owned();
    let batch = content::pocket_outgoing(vec![folder.clone(), file.clone()], vec!["内容".into()])?;
    assert_eq!(batch.len(), 2);
    assert!(matches!(&batch[0].source, Source::File(p, _) if p == &path));
    assert_eq!(batch[1].header.kind, Kind::Text);
    assert_eq!(batch[1].header.size, 6);
    assert!(content::pocket_outgoing(vec![folder], vec![]).is_err());
    assert!(content::pocket_outgoing(vec![], vec!["a".repeat(MAX_TEXT as usize + 1)]).is_err());
    fs::remove_file(path)?;
    assert!(content::pocket_outgoing(vec![file], vec![]).is_err());
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn pocket_exports_duplicate_images_under_the_received_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = history(dir.path());
    store
        .db
        .lock()
        .unwrap()
        .attach_outputs(dir.path().into())
        .map_err(anyhow::Error::msg)?;
    let png = crate::clipboard::encode_png(&image::RgbaImage::new(2, 2).into()).unwrap();
    let first = receive(&store, Kind::Image, "first.png", &png)?;
    let second = receive(&store, Kind::Image, "second.jpg", &png)?;
    assert_eq!(first, second);
    let path =
        content::pocket_image(&store.db, &second, "second.jpg").map_err(anyhow::Error::msg)?;
    assert!(Path::new(&path).ends_with("second.png"));
    assert_eq!(fs::read(path)?, png);
    Ok(())
}

#[cfg(any(target_os = "macos", windows))]
#[test]
fn disconnect_stops_only_pocket_sends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let transfers = Transfers::new(history(dir.path()));
    let clip = transfers.begin("clip")?;
    let pocket = transfers.begin("pocket:batch")?;
    transfers.stop_pocket();
    assert!(*pocket.borrow());
    assert!(!*clip.borrow());
    Ok(())
}
