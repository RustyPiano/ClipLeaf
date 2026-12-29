use super::*;
use crate::storage::{encode_file_paths, test_support::set_directory};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Pair {
    a: Node,
    b: Node,
    root: PathBuf,
}

async fn wait_for_cleanup(root: &Path) {
    let received = root.join("received");
    until(|| {
        !received.read_dir().unwrap().any(|entry| {
            entry
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "discard")
        })
    })
    .await;
}

impl Pair {
    async fn new() -> Self {
        let mut a = Node::new("source").await;
        let mut b = Node::new("destination").await;
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root).unwrap();
        set_directory(&mut b.db.lock().unwrap(), &root);
        let group = roster(&[&a, &b]);
        a.group(&group, false);
        b.group(&group, false);
        a.connect(&[&b]);
        b.connect(&[&a]);
        a.start();
        b.start();
        a.ready(1).await;
        b.ready(1).await;
        Self { a, b, root }
    }

    async fn copy(&self, paths: &[&Path]) -> String {
        let content = encode_file_paths(
            &paths
                .iter()
                .map(|p| p.to_str().unwrap().to_owned())
                .collect::<Vec<_>>(),
        );
        let mut item = test_item(
            &uuid::Uuid::new_v4().to_string(),
            content.as_bytes(),
            1,
            false,
            None,
        );
        item.content_type = ContentType::Files;
        item.timestamp = current_timestamp();
        item.copied_at = Some(item.timestamp);
        let a = &self.a.db;
        let id = a
            .lock()
            .unwrap()
            .insert(&item, 100)
            .unwrap()
            .0
            .unwrap_or(item.id);
        let record = a.lock().unwrap().sync_record(&id, false).unwrap().unwrap();
        loop {
            {
                let b = self.b.db.lock().unwrap();
                for row in b.get_recent_clip_previews(100).unwrap() {
                    if b.sync_record(&row.id, false).unwrap().is_some_and(|r| {
                        r.key == record.key
                            && r.copy.unwrap().stamp == record.copy.as_ref().unwrap().stamp
                    }) {
                        return row.id;
                    }
                }
            }
            self.b.host.refreshed.notified().await;
        }
    }

    fn hold(&self) -> std::sync::mpsc::Sender<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        *self.a.host.hold.lock().unwrap() = Some(rx);
        tx
    }

    async fn partial(&self, id: &str) {
        let path = self.root.join("received").join(format!("{id}.part"));
        until(|| {
            path.read_dir().is_ok_and(|mut entries| {
                entries.any(|e| fs::metadata(e.unwrap().path()).unwrap().len() == 65536)
            })
        })
        .await;
    }

    fn paths(&self, id: &str) -> Vec<PathBuf> {
        self.b
            .db
            .lock()
            .unwrap()
            .get_detail(id)
            .unwrap()
            .unwrap()
            .file_paths
            .into_iter()
            .map(PathBuf::from)
            .collect()
    }
}

impl Node {
    async fn stop(self) {
        let (tx, rx) = oneshot::channel();
        self.commands.send(Command::Stop(tx)).unwrap();
        rx.await.unwrap();
        self.commands.closed().await;
    }

    fn fetch(&self, id: &str) -> oneshot::Receiver<Result<(), String>> {
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(Command::FetchFiles(id.into(), tx))
            .unwrap();
        rx
    }

    async fn status_for(&self, id: &str) -> Result<files::Status, String> {
        let (tx, rx) = oneshot::channel();
        self.commands
            .send(Command::FileStatus(id.into(), tx))
            .unwrap();
        rx.await.unwrap()
    }
}

#[tokio::test]
async fn tree_names_links_migration_leave_and_cleanup() {
    timeout(Duration::from_secs(4), async {
        let pair = Pair::new().await;
        let tree = pair.root.join("tree");
        let nested = tree.join("nested");
        fs::create_dir_all(nested.join("empty")).unwrap();
        let first = pair.root.join("a.txt");
        let second = nested.join("a.txt");
        fs::write(&first, b"one").unwrap();
        fs::write(&second, b"two").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            fs::set_permissions(&second, fs::Permissions::from_mode(0o755)).unwrap();
            symlink(&second, tree.join("inside")).unwrap();
            symlink(&first, tree.join("outside")).unwrap();
            symlink(&pair.root, tree.join("skip")).unwrap();
            symlink("nowhere", tree.join("broken")).unwrap();
        }
        let id = pair.copy(&[&first, &second, &tree]).await;
        let state = pair.b.status_for(&id).await.unwrap();
        assert!(state.online && !state.ready && !state.changed);
        assert_eq!(state.total, 0);
        pair.b.fetch(&id).await.unwrap().unwrap();
        let paths = pair.paths(&id);
        assert_eq!(paths[1].file_name().unwrap(), "a (2).txt");
        assert_eq!(fs::read(&paths[0]).unwrap(), b"one");
        assert_eq!(fs::read(&paths[1]).unwrap(), b"two");
        assert!(paths[2].join("nested/empty").is_dir());
        assert_eq!(
            paths[0].metadata().unwrap().modified().unwrap(),
            first.metadata().unwrap().modified().unwrap()
        );
        {
            let db = pair.b.db.lock().unwrap();
            assert!(db.usage().unwrap().received_bytes >= 9);
            assert!(db.check_sequence_files(std::slice::from_ref(&id)).is_ok());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert!(paths[2].join("inside").is_symlink());
            assert_eq!(fs::read(paths[2].join("inside")).unwrap(), b"two");
            assert!(!paths[2].join("outside").is_symlink());
            assert_eq!(fs::read(paths[2].join("outside")).unwrap(), b"one");
            assert!(!paths[2].join("skip").exists());
            assert!(!paths[2].join("broken").is_symlink());
            assert_ne!(paths[1].metadata().unwrap().permissions().mode() & 0o100, 0);
        }
        let (reply, rx) = oneshot::channel();
        pair.b.commands.send(Command::Leave(reply)).unwrap();
        rx.await.unwrap().unwrap();
        let state = pair.b.status_for(&id).await.unwrap();
        assert!(state.ready && !state.online);
        let dest = pair.root.join("moved");
        fs::create_dir(&dest).unwrap();
        crate::migration::migrate_received(&pair.root, &dest).unwrap();
        let db_path = dest.join("clipleaf.db");
        pair.b.db.lock().unwrap().backup_to_path(&db_path).unwrap();
        let mut moved = ClipStorage::new(&db_path).unwrap();
        let item = moved.get_for_merge(&id, 100000).unwrap().unwrap();
        let files: Vec<PathBuf> = serde_json::from_slice(&item.content).unwrap();
        assert!(files[0].starts_with(dest.canonicalize().unwrap()));
        assert_eq!(fs::read(&files[0]).unwrap(), b"one");
        moved
            .batch_update_pin(std::slice::from_ref(&id), true, 100)
            .unwrap();
        let export = dest.join("favorites.json");
        assert_eq!(moved.export_pinned_to(&export).unwrap(), (0, 1));
        assert!(moved.export_pinned().unwrap().items.is_empty());
        moved.create_pinned_text("recent", None).unwrap();
        moved
            .touch_timestamps(std::slice::from_ref(&id), 1.)
            .unwrap();
        let candidates = moved.previous_candidates().unwrap();
        let (selected, resolved) = crate::paste::select_previous(&candidates).unwrap();
        assert_eq!(selected, id);
        assert_eq!(resolved.unwrap().len(), files.len());
        moved.delete(&id).unwrap();
        assert!(!moved.previous_is_current(&candidates).unwrap());
        moved.undo_delete(&id, 100).unwrap();
        assert!(moved.get_by_id(&id).unwrap().is_some());
        moved.batch_delete(std::slice::from_ref(&id)).unwrap();
        assert!(!files[0].parent().unwrap().exists());
        pair.b.db.lock().unwrap().trim_history(0, 0).unwrap();
        assert!(!paths[0].parent().unwrap().exists());
        drop(moved);
        wait_for_cleanup(&dest).await;
        wait_for_cleanup(&pair.root).await;
        pair.a.stop().await;
        pair.b.stop().await;
        fs::remove_dir_all(pair.root).unwrap();
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn reconnect_cancel_and_text_while_receiving() {
    let pair = timeout(net::HANDSHAKE, Pair::new())
        .await
        .expect("connect peers");
    let path = pair.root.join("large");
    let content = vec![23; 1024 * 1024];
    fs::write(&path, &content).unwrap();
    let id = timeout(net::HANDSHAKE, pair.copy(&[&path]))
        .await
        .expect("share file");
    timeout(Duration::from_secs(6), async {
        let hold = pair.hold();
        let first = pair.b.fetch(&id);
        let second = pair.b.fetch(&id);
        pair.partial(&id).await;
        pair.a.copy("fast");
        until(|| pair.b.count() == 2).await;
        let (tx, rx) = oneshot::channel();
        pair.b
            .commands
            .send(Command::CancelFiles(id.clone(), tx))
            .unwrap();
        rx.await.unwrap().unwrap();
        for waiting in [first, second] {
            assert_eq!(waiting.await.unwrap().unwrap_err(), "remote_cancelled");
        }
        hold.send(()).unwrap();
        assert_eq!(pair.b.status_for(&id).await.unwrap().received, 65536);
    })
    .await
    .expect("cancel both readers after the first chunk");
    timeout(net::HANDSHAKE, async {
        let hold = pair.hold();
        let next = pair.b.fetch(&id);
        until(|| pair.a.host.offsets.lock().unwrap().len() == 2).await;
        let part = pair.root.join("received").join(format!("{id}.part"));
        until(|| {
            let entry = part.read_dir().unwrap().next().unwrap().unwrap();
            fs::metadata(entry.path()).unwrap().len() == 131072
        })
        .await;
        pair.b
            .inspect(|e| e.peers.values().next().unwrap().link.close())
            .await;
        hold.send(()).unwrap();
        next.await.unwrap().unwrap();
        assert_eq!(*pair.a.host.offsets.lock().unwrap(), [0, 65536, 131072]);
    })
    .await
    .expect("resume the transfer after reconnecting");
    timeout(Duration::from_secs(6), async {
        let received = pair.paths(&id);
        assert_eq!(fs::read(&received[0]).unwrap(), content);
        fs::write(&path, b"recopied").unwrap();
        assert_eq!(pair.copy(&[&path]).await, id);
        assert!(pair.paths(&id).is_empty());
        until(|| !received[0].exists()).await;
        wait_for_cleanup(&pair.root).await;
        pair.a.stop().await;
        pair.b.ready(0).await;
        assert!(!pair.b.status_for(&id).await.unwrap().online);
        assert_eq!(
            pair.b.fetch(&id).await.unwrap().unwrap_err(),
            "remote_device_offline"
        );
        pair.b.stop().await;
        fs::remove_dir_all(pair.root).unwrap();
    })
    .await
    .expect("clean up the previous copy and detect the offline source")
}

#[tokio::test]
async fn changing_and_deleting_a_source_during_a_read() {
    timeout(Duration::from_secs(4), async {
        let pair = Pair::new().await;
        let path = pair.root.join("changing");
        fs::write(&path, vec![1; 262144]).unwrap();
        let id = pair.copy(&[&path]).await;
        let hold = pair.hold();
        let fetch = pair.b.fetch(&id);
        pair.partial(&id).await;
        fs::write(&path, b"replacement").unwrap();
        hold.send(()).unwrap();
        fetch.await.unwrap().unwrap();
        let received = pair.paths(&id);
        assert_eq!(fs::read(&received[0]).unwrap(), b"replacement");
        let state = pair.b.status_for(&id).await.unwrap();
        assert!(state.changed && state.ready);
        let saved = pair.root.join("saved");
        fs::rename(&path, &saved).unwrap();
        assert!(pair.b.status_for(&id).await.unwrap().ready);
        fs::rename(&saved, &path).unwrap();
        fs::write(&path, vec![3; 524288]).unwrap();
        assert!(!pair.b.status_for(&id).await.unwrap().ready);
        let hold = pair.hold();
        let fetch = pair.b.fetch(&id);
        pair.partial(&id).await;
        fs::remove_file(&path).unwrap();
        hold.send(()).unwrap();
        assert_eq!(fetch.await.unwrap().unwrap_err(), "remote_file_missing");
        assert_eq!(
            pair.b.status_for(&id).await.unwrap_err(),
            "remote_file_missing"
        );
        assert!(pair.paths(&id).is_empty());
        until(|| !received[0].exists()).await;
        wait_for_cleanup(&pair.root).await;
        pair.a.stop().await;
        pair.b.stop().await;
        fs::remove_dir_all(pair.root).unwrap();
    })
    .await
    .unwrap()
}
