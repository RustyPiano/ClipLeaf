use super::*;
use crate::storage::{
    encode_file_paths,
    test_support::{cleanup_db, memory as empty, temp_db_path, test_item},
};
use crate::sync::wire::Member;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn sharing_requires_a_sync_record_and_another_member() {
    let mut db = empty();
    let old = copy(&db, "old", 1);
    assert!(!db.shares_clip(&old).unwrap());
    let mut group = roster(2);
    join(&mut db, 0, &group);
    assert!(!db.shares_clip(&old).unwrap());
    let recent = copy(&db, "recent", 2);
    assert!(db.shares_clip(&recent).unwrap());
    let mut private = test_item("private", b"local", 3, false, None);
    private.local_only = Some(true);
    db.insert(&private, 100).unwrap();
    assert!(db
        .recopy("private", &hash_bytes(b"local"), None, false)
        .unwrap()
        .is_none());
    assert!(!db.shares_clip("private").unwrap());
    pin(&db, &old, true);
    db.set_sync_favorites(true).unwrap();
    db.save_peer_have("1", &Have::new(), false, Some(0))
        .unwrap();
    assert!(!db.shares_clip(&old).unwrap());
    db.save_peer_have("1", &Have::new(), true, Some(0)).unwrap();
    assert!(db.shares_clip(&old).unwrap());
    db.save_peer_have("1", &Have::new(), true, None).unwrap();
    assert!(!db.shares_clip(&recent).unwrap());
    assert!(db.shares_clip(&old).unwrap());
    db.set_sync_clipboard(true, false).unwrap();
    assert!(!db.shares_clip(&recent).unwrap());
    group.members[1].removed = true;
    db.merge_group(&group).unwrap();
    assert!(!db.shares_clip(&recent).unwrap());
}

fn roster(n: usize) -> Group {
    Group {
        relay: "relay".into(),
        relay_changed: 1,
        members: (0..n)
            .map(|i| Member {
                device: i.to_string(),
                platform: "desktop".into(),
                name: format!("Laptop{i}"),
                changed: 1,
                removed: false,
            })
            .collect(),
    }
}

fn test_clock(step: i64) -> i64 {
    static BASE: std::sync::LazyLock<i64> =
        std::sync::LazyLock::new(|| (jiff::Timestamp::now().as_millisecond() + 86_400_000) << 16);
    *BASE + step * 16
}

fn join(db: &mut ClipStorage, i: usize, group: &Group) {
    db.sync_secret(&i.to_string(), "app").unwrap();
    db.save_device_id(&i.to_string()).unwrap();
    db.merge_group(group).unwrap();
    db.set_sync_clipboard(false, true).unwrap();
}

fn devices<const N: usize>() -> [ClipStorage; N] {
    let group = roster(N);
    std::array::from_fn(|i| {
        let mut db = empty();
        join(&mut db, i, &group);
        db.set_sync_favorites(true).unwrap();
        db
    })
}

fn copy(db: &ClipStorage, text: &str, time: i64) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    db.insert(&test_item(&id, text.as_bytes(), time, false, None), 100)
        .unwrap()
        .0
        .unwrap_or(id)
}

fn record(db: &ClipStorage, id: &str) -> Record {
    db.sync_record(id, true).unwrap().unwrap()
}

fn pin(db: &ClipStorage, id: &str, value: bool) {
    db.batch_update_pin(&[id.to_owned()], value, 100).unwrap();
}

fn apply(db: &ClipStorage, r: &Record) -> Applied {
    db.apply_record(r, None, &Settings::default())
        .unwrap()
        .change
}

fn send(from: &ClipStorage, to: &ClipStorage, limit: usize, settings: &Settings) -> Vec<Record> {
    let have = to.sync_have().unwrap();
    from.save_peer_have(
        &device(&to.conn).unwrap(),
        &have,
        favorites(&to.conn).unwrap(),
        to.sync_options().unwrap().history_since,
    )
    .unwrap();
    let changes = from
        .export_changes(&have, favorites(&to.conn).unwrap(), false)
        .unwrap();
    let count = changes.records.len();
    for r in changes.records.iter().take(limit) {
        if to.apply_record(r, None, settings).unwrap().change == Applied::NeedContent {
            let body = from
                .sync_payload(&r.key, &r.hash, favorites(&to.conn).unwrap())
                .unwrap();
            assert_ne!(
                to.apply_record(r, Some(body), settings).unwrap().change,
                Applied::NeedContent
            );
        }
    }
    if limit >= count {
        to.confirm_received(&device(&from.conn).unwrap(), &changes.covers)
            .unwrap();
    }
    changes.records
}

fn transfer(from: &ClipStorage, to: &ClipStorage) {
    send(from, to, usize::MAX, &Settings::default());
}

fn only(db: &ClipStorage) -> String {
    let ids = ids(db);
    assert_eq!(ids.len(), 1);
    ids[0].clone()
}

fn ids(db: &ClipStorage) -> Vec<String> {
    db.conn
        .prepare("SELECT id FROM clips ORDER BY content, label")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_>>()
        .unwrap()
}

#[test]
fn excessive_remote_numbers_do_not_change_the_clock_or_history() {
    let [mut a, mut b] = devices::<2>();
    let id = a.create_pinned_text("value", None).unwrap().id;
    let original = record(&a, &id);
    a.delete(&id).unwrap();
    let deleted = deletions(&a.conn).unwrap().pop().unwrap();
    let before = snapshot(&b, "");
    let clock = || {
        b.conn
            .query_row("SELECT clock FROM sync_identity", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    let first = clock();
    for n in [i64::MAX - 1, i64::MAX] {
        let mut bad = original.clone();
        bad.copy.as_mut().unwrap().stamp.time = n;
        assert!(b.apply_record(&bad, None, &Settings::default()).is_err());
        let mut bad = original.clone();
        bad.label.as_mut().unwrap().stamp.seq = n;
        assert!(b.apply_record(&bad, None, &Settings::default()).is_err());
        let mut bad = deleted.clone();
        bad.deleted
            .as_mut()
            .unwrap()
            .seen_pin
            .as_mut()
            .unwrap()
            .time = n;
        assert!(b.apply_record(&bad, None, &Settings::default()).is_err());
        let ranges: Ranges = parse(&format!("[[1,{n}]]")).unwrap();
        let have = Have::from([("1".into(), ranges.clone())]);
        assert!(b.save_peer_have("0", &have, true, Some(0)).is_err());
        assert!(b.adopt_have(&have).is_err());
        assert!(b.confirm_received("0", &ranges).is_err());
    }
    let too_high = Have::from([("1".into(), Ranges::up_to(MAX_SEQUENCE))]);
    assert!(b.save_peer_have("0", &too_high, true, Some(0)).is_err());
    let mut bad = original.clone();
    bad.copy.as_mut().unwrap().value.copied_at = f64::MAX;
    assert!(b.apply_record(&bad, None, &Settings::default()).is_err());
    for position in [-1, MAX_PIN_ORDER + 1, i32::MAX] {
        let mut bad = original.clone();
        bad.pin.as_mut().unwrap().value = Some(position);
        assert!(b.apply_record(&bad, None, &Settings::default()).is_err());
    }
    assert_eq!(clock(), first);
    for relay in [true, false] {
        let mut bad = roster(2);
        bad.relay_changed = 8;
        if relay {
            bad.relay_changed = i64::MAX - 1;
        } else {
            bad.members[1].changed = i64::MAX - 1;
        }
        assert!(b.merge_group(&bad).is_err());
        assert_eq!(b.sync_group().unwrap(), Some(roster(2)));
    }
    assert_eq!(snapshot(&b, ""), before);
    let id = copy(&b, "still works", 1);
    assert_eq!(stamp(&record(&b, &id).copy).unwrap().seq, 1);
    b.update_text_content(&id, "edited").unwrap();
    b.delete(&id).unwrap();
    let mut group = roster(2);
    group.members[0].changed = b.sync_time().unwrap();
    group.members[0].removed = true;
    b.merge_group(&group).unwrap();
}

#[test]
fn highest_accepted_pin_does_not_block_new_favorites() {
    let [a, b] = devices::<2>();
    let id = a.create_pinned_text("first", None).unwrap().id;
    let mut r = record(&a, &id);
    r.pin.as_mut().unwrap().value = Some(MAX_PIN_ORDER);
    apply(&b, &r);
    let second = b.create_pinned_text("second", None).unwrap();
    assert_eq!(second.pin_order, Some(2));
    for item in b.export_changes(&Have::new(), true, true).unwrap().records {
        validate_numbers(&item).unwrap();
    }
}

#[test]
fn exhausted_local_counters_roll_back_and_do_not_prevent_leaving() {
    let [mut a, b] = devices::<2>();
    a.conn
        .execute("UPDATE sync_identity SET clock=?1", [i64::MAX])
        .unwrap();
    assert!(a.sync_time().is_err());
    assert_eq!(
        a.conn
            .query_row("SELECT typeof(clock) FROM sync_identity", [], |r| r
                .get::<_, String>(0))
            .unwrap(),
        "integer"
    );
    a.leave_group().unwrap();
    assert!(!a.is_paired());
    b.conn
        .execute("UPDATE sync_identity SET seq=?1", [i64::MAX])
        .unwrap();
    assert!(b.create_pinned_text("blocked", None).is_err());
    assert!(ids(&b).is_empty());
}

#[test]
fn deleting_history_does_not_wait_for_a_clipboard_only_peer() {
    let [mut a, _b] = devices::<2>();
    let id = copy(&a, "local", 1);
    a.delete(&id).unwrap();
    a.save_peer_have("1", &Have::new(), false, None).unwrap();
    assert!(deletions(&a.conn).unwrap().is_empty());
    a.set_sync_clipboard(true, false).unwrap();
    let id = copy(&a, "private", 2);
    a.delete(&id).unwrap();
    assert!(deletions(&a.conn).unwrap().is_empty());
}

#[test]
fn favorite_deletions_follow_consent_across_relays_and_collection() {
    let [mut a, b, c] = devices::<3>();
    c.set_sync_favorites(false).unwrap();
    let id = a.create_pinned_text("42", None).unwrap().id;
    transfer(&a, &b);
    a.delete(&id).unwrap();
    let tombstone = deletions(&a.conn).unwrap().pop().unwrap();
    let seq = tombstone.deleted.as_ref().unwrap().stamp.seq;
    for all in [false, true] {
        let changes = a.export_changes(&Have::new(), false, all).unwrap();
        assert!(changes.records.is_empty());
        assert!(!changes.covers.contains(seq));
    }
    transfer(&a, &c);
    assert_eq!(deletions(&a.conn).unwrap().len(), 1);
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    assert!(b
        .export_changes(&Have::new(), false, false)
        .unwrap()
        .records
        .is_empty());
    transfer(&a, &b);
    assert!(deletions(&a.conn).unwrap().is_empty());
    assert!(!a
        .export_changes(&Have::new(), false, false)
        .unwrap()
        .covers
        .contains(seq));
    let history = copy(&a, "history", 1);
    pin(&a, &history, true);
    transfer(&a, &c);
    assert_eq!(ids(&c).len(), 1);
    a.delete(&history).unwrap();
    transfer(&a, &c);
    assert!(ids(&c).is_empty());
}

#[test]
fn reenabled_peer_retires_a_favorite_deleted_while_sharing_was_off() {
    let [mut a, b] = devices::<2>();
    let id = a.create_pinned_text("42", None).unwrap().id;
    transfer(&a, &b);
    b.set_sync_favorites(false).unwrap();
    let other = a.create_pinned_text("other", None).unwrap().id;
    a.reorder_pinned(&id, "down").unwrap();
    a.delete(&id).unwrap();
    assert!(send(&a, &b, usize::MAX, &Settings::default()).is_empty());
    assert!(deletions(&a.conn).unwrap().is_empty());
    assert_eq!(ids(&b).len(), 1);
    b.set_sync_favorites(true).unwrap();
    transfer(&a, &b);
    transfer(&b, &a);
    transfer(&a, &b);
    assert_eq!(only(&a), other);
    assert_eq!(record(&b, &only(&b)).inline.unwrap().text, "other");
    assert!(send(&a, &b, usize::MAX, &Settings::default()).is_empty());
}

#[test]
fn stricter_secret_rules_on_the_receiver_do_not_reject_a_record() {
    let [a, b] = devices::<2>();
    let secret = format!("ghp_{}", "a".repeat(38));
    let id = copy(&a, "shared", 1);
    let mut r = record(&a, &id);
    let info = &mut r.copy.as_mut().unwrap().value;
    info.source_url = Some(format!("https://example.org/{secret}"));
    r.inline = Some(Content {
        text: secret.clone(),
        html: None,
    });
    r.hash = hash_bytes(secret.as_bytes());
    r.content_bytes = secret.len() as u64;
    assert!(matches!(apply(&b, &r), Applied::Inserted(_)));
}

#[test]
fn secret_labels_stay_local_on_create_edit_import_and_pairing() {
    let [a, b] = devices::<2>();
    let secret = format!("ghp_{}", "a".repeat(38));
    a.create_pinned_text("secret", Some(secret.clone()))
        .unwrap();
    let id = a.create_pinned_text("edited", None).unwrap().id;
    a.set_clip_label(&id, Some(secret.clone())).unwrap();
    let mut old = empty();
    let mut item = test_item("old", b"old", 1, true, Some(1));
    item.label = Some(secret.clone());
    old.insert(&item, 100).unwrap();
    assert_eq!(
        a.import_pinned(old.export_pinned().unwrap()).unwrap(),
        (1, 0)
    );
    assert_eq!(a.favorite_counts().unwrap(), (3, 3));
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    assert!(a
        .export_changes(&Have::new(), true, true)
        .unwrap()
        .records
        .is_empty());
    old.conn
        .execute("UPDATE clips SET local_only=0", [])
        .unwrap();
    join(&mut old, 0, &roster(2));
    assert_eq!(old.favorite_counts().unwrap(), (1, 1));
    assert_eq!(old.set_sync_favorites(true).unwrap(), 1);
    assert!(old.sync_record("old", true).unwrap().is_none());
}

#[test]
fn recopy_checks_the_written_content_and_respects_plain_text() {
    let [a, b] = devices::<2>();
    let mut item = test_item("rich", b"hello", 1, false, None);
    item.html = Some("<b>hello</b>".into());
    a.insert(&item, 100).unwrap();
    let before = record(&a, &item.id);
    assert!(a
        .recopy(&item.id, &hash_bytes(b"old"), None, true)
        .unwrap()
        .is_none());
    assert!(a
        .recopy(&item.id, &before.hash, None, false)
        .unwrap()
        .is_none());
    assert_eq!(record(&a, &item.id), before);
    a.recopy(&item.id, &before.hash, item.html.as_deref(), true)
        .unwrap()
        .unwrap();
    let plain = record(&a, &item.id);
    let content = plain.inline.unwrap();
    assert!(content.html.is_none());
    assert_eq!(
        a.sync_payload(&plain.key, &plain.hash, false).unwrap(),
        Payload::Text(content)
    );
    transfer(&a, &b);
    assert!(b.get_by_id(&only(&b)).unwrap().unwrap().html.is_none());
    let local = a.get_by_id(&item.id).unwrap().unwrap();
    assert_eq!(local.html, item.html);
    assert_eq!(local.copied_at, item.copied_at);
    a.recopy(&item.id, &before.hash, item.html.as_deref(), false)
        .unwrap()
        .unwrap();
    transfer(&a, &b);
    assert_eq!(b.get_by_id(&only(&b)).unwrap().unwrap().html, item.html);
}

#[test]
fn local_annotation_and_use_do_not_publish_edits_or_change_the_copy_stamp() {
    let [a, b] = devices::<2>();
    let original = crate::qr::tests::qr_png("original", false);
    let mut item = test_item("image", &original, 1, false, None);
    item.content_type = ContentType::Image;
    a.insert(&item, 100).unwrap();
    let before = record(&a, "image");
    let body = crate::storage::test_support::annotation_body("{}", &image::RgbaImage::new(1, 1));
    let annotation = crate::storage::annotations::Annotation::decode(body).unwrap();
    a.update_annotation("image", Some(&annotation)).unwrap();
    a.touch_timestamps(std::slice::from_ref(&item.id), 2.)
        .unwrap();
    assert!(a
        .recopy("image", &before.hash, None, false)
        .unwrap()
        .is_none());
    assert_eq!(record(&a, "image"), before);
    assert_eq!(
        a.sync_payload(&before.key, &before.hash, true).unwrap(),
        Payload::Image(original.clone())
    );
    transfer(&a, &b);
    let received = b.get_by_id(&only(&b)).unwrap().unwrap();
    assert!(received.annotation.is_none());
    assert_eq!(received.content, original);
    b.update_annotation(&received.id, Some(&annotation))
        .unwrap();
    item.timestamp = 3.;
    item.copied_at = Some(3.);
    a.insert(&item, 100).unwrap();
    transfer(&a, &b);
    let stamp = record(&a, "image").copy.unwrap().stamp;
    let live = b
        .copied_item(&before.key, &stamp.device, stamp.seq)
        .unwrap()
        .unwrap();
    assert_eq!(live.id, received.id);
    assert!(live.annotation.is_none());
    assert_eq!(crate::output::image_bytes(&live), original);
    let local = b.get_by_id(&received.id).unwrap().unwrap();
    assert_eq!(crate::output::image_bytes(&local), annotation.png);
}

#[test]
fn image_cleanup_ignores_replayed_copies_without_deleting_on_peers() {
    let [a, b] = devices::<2>();
    let png = crate::qr::tests::qr_png("cleanup", false);
    let mut item = test_item("image", &png, 1, false, None);
    item.content_type = ContentType::Image;
    a.insert(&item, 100).unwrap();
    let older = record(&a, "image");
    item.timestamp = 2.;
    item.copied_at = Some(2.);
    a.insert(&item, 100).unwrap();
    let latest = record(&a, "image");
    assert!(matches!(
        b.apply_record(&latest, Some(Payload::Image(png)), &Settings::default())
            .unwrap()
            .change,
        Applied::Inserted(_)
    ));
    let id = only(&b);
    let storage = std::sync::Mutex::new(b);
    let mut removed = Vec::new();
    let selected = storage
        .lock()
        .unwrap()
        .cleanup_previews(0, current_timestamp())
        .unwrap();
    let (result, _) =
        ClipStorage::clean_images(&storage, 0, current_timestamp(), &mut removed, &selected)
            .unwrap();
    assert_eq!(result.images, 1);
    assert_eq!(removed, [id]);
    let b = storage.into_inner().unwrap();
    assert!(deletions(&b.conn).unwrap().is_empty());
    assert_eq!(apply(&b, &latest), Applied::Ignored);
    assert_eq!(apply(&b, &older), Applied::Ignored);
    a.set_clip_label("image", Some("new".into())).unwrap();
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    transfer(&b, &a);
    assert_eq!(only(&a), "image");
    pin(&a, "image", true);
    transfer(&a, &b);
    assert!(pinned(&record(&b, &only(&b))));
}

#[test]
fn oversized_images_skip_only_the_image_even_with_a_delete() {
    let [mut a, b] = devices::<2>();
    let mut item = test_item("image", b"bytes", 1, false, None);
    item.content_type = ContentType::Image;
    a.insert(&item, 100).unwrap();
    let mut r = record(&a, "image");
    r.content_bytes = crate::storage::MAX_IMAGE_BYTES;
    assert_eq!(apply(&b, &r), Applied::NeedContent);
    r.content_bytes += 1;
    assert_eq!(apply(&b, &r), Applied::Ignored);
    transfer(&a, &b);
    a.delete("image").unwrap();
    r.deleted = deletions(&a.conn).unwrap().pop().unwrap().deleted;
    r.copy.as_mut().unwrap().stamp.time = r.deleted.as_ref().unwrap().stamp.time + 1;
    assert!(matches!(apply(&b, &r), Applied::Deleted(_)));
    assert!(ids(&b).is_empty());
    copy(&a, "after", 2);
    transfer(&a, &b);
    assert_eq!(record(&b, &only(&b)).inline.unwrap().text, "after");
}

#[test]
fn upgrading_an_existing_pair_preserves_history_until_disabled() {
    let [db, _other] = devices::<2>();
    let before = copy(&db, "before", 1);
    db.conn
        .execute_batch(
            "
        ALTER TABLE sync_identity DROP COLUMN history_since;
        ALTER TABLE sync_peers DROP COLUMN history_since;
    ",
        )
        .unwrap();
    initialize(&db.conn).unwrap();
    assert_eq!(db.sync_options().unwrap().history_since, Some(0));
    assert!(db.shares_clip(&before).unwrap());
    db.set_sync_clipboard(true, false).unwrap();
    let private = copy(&db, "private", 2);
    db.set_sync_clipboard(true, true).unwrap();
    assert!(!db.shares_clip(&private).unwrap());
    assert!(db.shares_clip(&copy(&db, "after", 3)).unwrap());
}

#[test]
fn restart_identity_clock_options_and_machine_change() {
    let path = temp_db_path("sync");
    let mut db = ClipStorage::new(&path).unwrap();
    let old = copy(&db, "pre-pair", 1);
    assert!(db.sync_record(&old, true).unwrap().is_none());
    let secret = db.sync_secret("0", "app").unwrap();
    db.save_device_id("0").unwrap();
    db.merge_group(&roster(2)).unwrap();
    assert_eq!(db.sync_options().unwrap(), SyncOptions::default());
    db.set_sync_clipboard(false, false).unwrap();
    db.set_sync_favorites(true).unwrap();
    let id = copy(&db, "new", 2);
    let first = record(&db, &id).copy.unwrap().stamp;
    assert_eq!(first.seq, 1);
    observe(&db.conn, first.time + (60000 << 16)).unwrap();
    drop(db);
    let mut db = ClipStorage::new(&path).unwrap();
    assert_eq!(db.sync_secret("0", "app").unwrap(), secret);
    assert_eq!(
        db.sync_options().unwrap(),
        SyncOptions {
            clipboard: Some(false),
            history_since: None,
            favorites: Some(true)
        }
    );
    let next = record(&db, &copy(&db, "new", 3)).copy.unwrap().stamp;
    assert_eq!(next.seq, 2);
    assert!(next.time > first.time + (60000 << 16));
    let different = db.sync_secret("0", "preview").unwrap();
    assert_ne!(secret, different);
    assert_ne!(different, db.sync_secret("1", "preview").unwrap());
    assert!(db.sync_group().unwrap().is_none());
    assert!(db.sync_record(&id, true).unwrap().is_none());
    assert_eq!(db.usage().unwrap().total, 2);
    assert_eq!(db.sync_options().unwrap(), SyncOptions::default());
    drop(db);
    cleanup_db(&path);
}

#[test]
fn a_synced_computer_named_iphone_keeps_its_desktop_badge() {
    let [a, mut b] = devices::<2>();
    copy(&a, "sample", 1);
    transfer(&a, &b);
    let mut group = roster(2);
    group.members[0].changed = 3;
    group.members[0].name = "iPhone".into();
    b.merge_group(&group).unwrap();
    let item = b.get_preview_by_id(&only(&b)).unwrap().unwrap();
    assert_eq!(item.source_device.as_deref(), Some("iPhone"));
    assert!(!item.from_phone);
}

#[test]
fn merge_group_renames_indexes_removes_and_rejects_stale_members() {
    let [a, mut b] = devices::<2>();
    copy(&a, "sample", 1);
    transfer(&a, &b);
    let id = only(&b);
    assert_eq!(
        b.get_detail(&id).unwrap().unwrap().source_device.as_deref(),
        Some("Laptop0")
    );
    let mut g = roster(2);
    g.members[0].changed = 3;
    g.members[0].name = "Studio杭州".into();
    g.relay = "new".into();
    g.relay_changed = 3;
    b.merge_group(&g).unwrap();
    assert_eq!(b.merge_group(&roster(2)).unwrap().unwrap(), g);
    assert!(b.search_clip_previews("Laptop0").unwrap().is_empty());
    assert_eq!(b.search_clip_previews("杭州").unwrap().len(), 1);
    assert_eq!(
        b.search_clip_previews("studio sample").unwrap()[0]
            .source_device
            .as_deref(),
        Some("Studio杭州")
    );
    assert_eq!(copy(&b, "sample", 2), id);
    assert!(b.get_detail(&id).unwrap().unwrap().source_device.is_none());
    assert!(b.search_clip_previews("studio").unwrap().is_empty());
    g.members[1].removed = true;
    g.members[1].changed = 5;
    b.merge_group(&Group {
        members: vec![Member {
            changed: 50,
            removed: false,
            name: "offline rename".into(),
            ..g.members[1].clone()
        }],
        ..g.clone()
    })
    .unwrap();
    assert!(b.merge_group(&g).unwrap().is_none());
    assert_eq!(only(&b), id);
    assert!(b.sync_group().unwrap().is_none());
    assert!(b.sync_record(&id, true).unwrap().is_none());
}

#[test]
fn privacy_is_per_field_and_old_favorites_are_checked() {
    let mut a = empty();
    let secret = format!("ghp_{}", "a".repeat(38));
    let mut legacy = test_item("legacy", secret.as_bytes(), 1, true, Some(1));
    legacy.local_only = None;
    a.insert(&legacy, 100).unwrap();
    let mut private = test_item("private", b"hidden", 2, true, Some(2));
    private.local_only = Some(true);
    a.insert(&private, 100).unwrap();
    let [restored, peer] = devices::<2>();
    assert_eq!(
        restored.import_pinned(a.export_pinned().unwrap()).unwrap(),
        (2, 0)
    );
    transfer(&restored, &peer);
    assert!(ids(&peer).is_empty());
    join(&mut a, 0, &roster(2));
    assert_eq!(a.set_sync_favorites(true).unwrap(), 2);
    assert!(a
        .export_changes(&Have::new(), true, true)
        .unwrap()
        .records
        .is_empty());
    let mut item = test_item("clean", b"clean", 3, false, None);
    item.html = Some(secret.clone());
    item.source_url = Some("https://example.org".into());
    a.insert(&item, 100).unwrap();
    let r = record(&a, "clean");
    assert!(r.inline.unwrap().html.is_none());
    assert_eq!(r.copy.unwrap().value.source_url, item.source_url);
    item.html = Some("<i>clean</i>".into());
    item.source_url = Some(format!("https://example.org/{secret}"));
    a.insert(&item, 100).unwrap();
    let r = record(&a, "clean");
    assert_eq!(r.inline.unwrap().html, item.html);
    assert!(r.copy.unwrap().value.source_url.is_none());
    item.original_text = Some("never-forward-this".into());
    a.insert(&item, 100).unwrap();
    assert!(!json(&record(&a, "clean"))
        .unwrap()
        .contains("never-forward-this"));
    item.local_only = Some(true);
    a.insert(&item, 100).unwrap();
    assert!(a.sync_record("clean", true).unwrap().is_none());
    assert!(a
        .export_changes(&Have::new(), true, true)
        .unwrap()
        .records
        .is_empty());
}

#[test]
fn editing_preserves_privacy_and_identical_text_does_not_write() {
    let [a, b] = devices::<2>();
    let mut item = test_item("private", b"password", 1, false, None);
    item.local_only = Some(true);
    a.insert(&item, 100).unwrap();
    let secret = format!("ghp_{}", "a".repeat(38));
    let favorite = a.create_pinned_text(&secret, None).unwrap();
    for id in ["private", favorite.id.as_str()] {
        assert!(a.update_text_content(id, &format!("edited {id}")).unwrap());
        assert_eq!(a.get_by_id(id).unwrap().unwrap().local_only, Some(true));
    }
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    let mut rich = test_item("rich", b"text", 2, false, None);
    rich.html = Some("<b>text</b>".into());
    a.insert(&rich, 100).unwrap();
    let before = a.conn.total_changes();
    assert!(a.update_text_content("rich", "text").unwrap());
    assert_eq!(a.conn.total_changes(), before);
    assert_eq!(a.get_by_id("rich").unwrap().unwrap().html, rich.html);
}

#[test]
fn independent_fields_delete_undo_and_stale_replay() {
    let [mut a, b, c] = devices::<3>();
    let id = copy(&a, "same", 1);
    let other = copy(&b, "same", 2);
    a.set_clip_label(&id, Some("first".into())).unwrap();
    pin(&b, &other, true);
    transfer(&a, &b);
    transfer(&b, &a);
    assert_eq!(only(&a), id);
    let r = record(&a, &id);
    assert!(pinned(&r));
    assert_eq!(r.label.as_ref().unwrap().value.as_deref(), Some("first"));
    assert_eq!(record(&b, &other), r);
    transfer(&b, &c);
    a.delete(&id).unwrap();
    b.set_clip_label(&other, Some("late".into())).unwrap();
    transfer(&b, &a);
    assert!(ids(&a).is_empty());
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    a.save_peer_have("1", &b.sync_have().unwrap(), true, Some(0))
        .unwrap();
    assert_eq!(deletions(&a.conn).unwrap().len(), 1);
    transfer(&a, &c);
    a.save_peer_have("2", &c.sync_have().unwrap(), true, Some(0))
        .unwrap();
    assert!(deletions(&a.conn).unwrap().is_empty());
    assert_eq!(apply(&a, &r), Applied::Ignored);
    a.undo_delete(&id, 100).unwrap();
    transfer(&a, &b);
    let restored = record(&b, &only(&b));
    assert_eq!(
        restored.copy.as_ref().unwrap().value.copied_at,
        r.copy.unwrap().value.copied_at
    );
    assert!(pinned(&restored));
    assert_eq!(restored.label.unwrap().value.as_deref(), Some("first"));
}

#[test]
fn unseen_pin_survives_but_unpin_and_label_do_not_revive_deletion() {
    let [mut a, b] = devices::<2>();
    let id = copy(&a, "text", 1);
    transfer(&a, &b);
    let other = only(&b);
    pin(&b, &other, true);
    a.delete(&id).unwrap();
    transfer(&a, &b);
    transfer(&b, &a);
    assert!(pinned(&record(&a, &only(&a))));
    pin(&b, &other, false);
    transfer(&b, &a);
    assert!(ids(&a).is_empty());
    copy(&b, "text", 4);
    transfer(&b, &a);
    assert!(!pinned(&record(&a, &only(&a))));
}

#[test]
fn clear_suppresses_older_unseen_copy_then_label_but_not_pin() {
    let [a, b, c] = devices::<3>();
    let id = copy(&a, "text", 1);
    let first = record(&a, &id);
    transfer(&a, &c);
    copy(&a, "text", 2);
    let newer = record(&a, &id);
    assert!(matches!(apply(&b, &newer), Applied::Inserted(_)));
    b.clear_non_pinned().unwrap();
    assert_eq!(apply(&b, &first), Applied::Ignored);
    a.set_clip_label(&id, Some("label".into())).unwrap();
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    pin(&a, &id, true);
    transfer(&a, &b);
    let r = record(&b, &only(&b));
    assert_eq!(r.label.unwrap().value.as_deref(), Some("label"));
    pin(&a, &id, false);
    a.clear_non_pinned().unwrap();
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    assert!(deletions(&a.conn).unwrap().is_empty());
}

#[test]
fn disconnected_transfers_and_local_eviction_leave_holes() {
    let [a, b, c] = devices::<3>();
    let old = copy(&a, "old", 1);
    let first = record(&a, &old);
    copy(&a, "recent", 2);
    transfer(&a, &b);
    a.trim_history(1, 0).unwrap();
    let changes = a.export_changes(&Have::new(), true, false).unwrap();
    assert!(!changes.covers.contains(first.copy.unwrap().stamp.seq));
    transfer(&a, &c);
    assert_eq!(ids(&c).len(), 1);
    transfer(&b, &c);
    assert_eq!(ids(&c).len(), 2);
    c.trim_history(100, 1).unwrap();
    assert!(ids(&c).is_empty());
    assert!(deletions(&c.conn).unwrap().is_empty());
    transfer(&b, &c);
    assert!(ids(&c).is_empty());
    copy(&a, "one", 3);
    copy(&a, "two", 4);
    send(&a, &c, 1, &Settings::default());
    assert_eq!(record(&c, &only(&c)).inline.unwrap().text, "two");
    transfer(&a, &c);
    assert_eq!(ids(&c).len(), 2);
}

#[test]
fn adopted_history_and_favorites_require_consent_on_both_sides() {
    let [a, b] = devices::<2>();
    b.set_sync_favorites(false).unwrap();
    let old = copy(&a, "before", 1);
    let favorite = a
        .create_pinned_text("template", Some("title".into()))
        .unwrap();
    let hidden = record(&a, &favorite.id);
    assert!(a.sync_record(&favorite.id, false).unwrap().is_none());
    assert!(a.sync_payload(&hidden.key, &hidden.hash, false).is_err());
    b.adopt_have(&a.sync_have().unwrap()).unwrap();
    assert!(a
        .export_changes(&b.sync_have().unwrap(), false, true)
        .unwrap()
        .records
        .is_empty());
    let id = copy(&a, "after", 2);
    pin(&a, &id, true);
    transfer(&a, &b);
    let local = only(&b);
    let before = b.sync_have().unwrap();
    b.set_clip_label(&local, Some("private".into())).unwrap();
    pin(&b, &local, true);
    assert_eq!(b.sync_have().unwrap(), before);
    let hidden = b
        .export_changes(&a.sync_have().unwrap(), true, true)
        .unwrap();
    assert!(hidden.records.is_empty());
    assert_eq!(hidden.covers.last(), 0);
    let local_state = record(&b, &local);
    assert!(local_state.pin.is_none() && local_state.label.is_none());
    b.set_sync_favorites(true).unwrap();
    let all = a
        .export_changes(&b.sync_have().unwrap(), true, true)
        .unwrap();
    assert_eq!(all.records.len(), 2);
    assert!(all
        .records
        .iter()
        .any(|r| r.key == record(&a, &favorite.id).key));
    assert!(all.records.iter().all(|r| r.key != record(&a, &old).key));
    for r in all.records {
        apply(&b, &r);
    }
    assert_eq!(b.usage().unwrap().pinned, 2);
}

#[test]
fn disabled_favorites_keep_actual_label_and_order_times() {
    for later_remote in [true, false] {
        let [a, b] = devices::<2>();
        let id = a
            .create_pinned_text("one", Some("first".into()))
            .unwrap()
            .id;
        a.create_pinned_text("two", None).unwrap();
        transfer(&a, &b);
        let local = ids(&b)[0].clone();
        b.set_sync_favorites(false).unwrap();
        observe(&b.conn, test_clock(0)).unwrap();
        b.set_clip_label(&local, Some("new".into())).unwrap();
        b.reorder_pinned(&local, "down").unwrap();
        assert!(send(&b, &a, usize::MAX, &Settings::default()).is_empty());
        b.take_sync_keys().unwrap();
        if later_remote {
            observe(&a.conn, test_clock(1)).unwrap();
            a.set_clip_label(&id, Some("later".into())).unwrap();
        }
        b.begin_sync_favorites().unwrap();
        assert!(b
            .take_sync_keys()
            .unwrap()
            .contains(&record(&b, &local).key));
        for r in a
            .export_changes(&b.sync_have().unwrap(), true, true)
            .unwrap()
            .records
        {
            apply(&b, &r);
        }
        b.finish_sync_favorites().unwrap();
        transfer(&b, &a);
        let current = record(&b, &local);
        assert_eq!(current, record(&a, &id));
        assert_eq!(current.pin.unwrap().value, Some(2));
        assert_eq!(
            current.label.unwrap().value.as_deref(),
            Some(if later_remote { "later" } else { "new" })
        );
    }
}

#[test]
fn existing_favorites_match_by_label_import_and_reorder_stamp_only_changes() {
    let [a, b] = devices::<2>();
    let one = a.create_pinned_text("same", Some("a".into())).unwrap().id;
    let two = a.create_pinned_text("same", Some("b".into())).unwrap().id;
    let three = a.create_pinned_text("third", None).unwrap().id;
    b.create_pinned_text("same", Some("a".into())).unwrap();
    assert_eq!(b.import_pinned(a.export_pinned().unwrap()).unwrap(), (2, 1));
    transfer(&a, &b);
    transfer(&b, &a);
    assert_eq!(a.usage().unwrap().pinned, 3);
    let original = record(&a, &three);
    let have = a.sync_have().unwrap();
    a.reorder_pinned(&one, "down").unwrap();
    assert_eq!(original, record(&a, &three));
    let changes = a.export_changes(&have, true, false).unwrap();
    assert_eq!(changes.records.len(), 2);
    let have = a.sync_have().unwrap();
    a.move_pinned(&three, None).unwrap();
    assert_eq!(
        a.export_changes(&have, true, false).unwrap().records.len(),
        3
    );
    transfer(&a, &b);
    let first = &b.get_pinned_clip_previews(3).unwrap()[0];
    assert_eq!(record(&b, &first.id).inline.unwrap().text, "third");
    a.batch_delete(&[one, two]).unwrap();
    transfer(&a, &b);
    assert_eq!(b.usage().unwrap().pinned, 1);
}

#[test]
fn concurrent_edits_preserve_both_bodies_position_label_and_local_ids() {
    let [a, b] = devices::<2>();
    let id = a
        .create_pinned_text("first", Some("title".into()))
        .unwrap()
        .id;
    transfer(&a, &b);
    let other = only(&b);
    a.update_text_content(&id, "left").unwrap();
    b.update_text_content(&other, "right").unwrap();
    transfer(&a, &b);
    transfer(&b, &a);
    assert_eq!(record(&a, &id).inline.unwrap().text, "left");
    assert_eq!(record(&b, &other).inline.unwrap().text, "right");
    for db in [&a, &b] {
        let rows = db.get_pinned_clip_previews(10).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .all(|i| i.label.as_deref() == Some("title") && i.pin_order == Some(1)));
    }
}

#[test]
fn payload_must_match_and_is_not_acknowledged_before_commit() {
    let [a, b] = devices::<2>();
    let mut item = test_item("rich", b"body", 10, false, None);
    item.html = Some("h".repeat(INLINE_BYTES - 4));
    a.insert(&item, 100).unwrap();
    assert!(record(&a, "rich").inline.is_some());
    item.html.as_mut().unwrap().push('!');
    a.insert(&item, 100).unwrap();
    let r = record(&a, "rich");
    assert!(r.inline.is_none());
    let before = b.sync_have().unwrap();
    assert_eq!(apply(&b, &r), Applied::NeedContent);
    let body = a.sync_payload(&r.key, &r.hash, true).unwrap();
    let mut wrong = r.clone();
    wrong.content_bytes += 1;
    assert!(b
        .apply_record(&wrong, Some(body.clone()), &Settings::default())
        .is_err());
    for (text, html) in [("fail", item.html.clone()), ("body", None)] {
        let bad = Payload::Text(Content {
            text: text.into(),
            html,
        });
        assert!(b.apply_record(&r, Some(bad), &Settings::default()).is_err());
    }
    assert_eq!(b.sync_have().unwrap(), before);
    assert!(matches!(
        b.apply_record(&r, Some(body), &Settings::default())
            .unwrap()
            .change,
        Applied::Inserted(_)
    ));
    assert_eq!(apply(&b, &r), Applied::Ignored);
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(400, 200)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut image = test_item("photo", &png.into_inner(), 11, false, None);
    image.content_type = ContentType::Image;
    a.insert(&image, 100).unwrap();
    let image = record(&a, "photo");
    assert_eq!(apply(&b, &image), Applied::NeedContent);
    assert!(b
        .apply_record(&image, Some(Payload::Image(vec![0])), &Settings::default())
        .is_err());
    transfer(&a, &b);
    let preview = b.get_recent_clip_previews(1).unwrap().remove(0);
    let thumb = b.output_thumbnail(&preview.id).unwrap().unwrap();
    assert_eq!(image::load_from_memory(&thumb).unwrap().width(), 256);
}

#[test]
fn immediate_eviction_and_text_limits_do_not_fetch() {
    let [a, b, c, d] = devices::<4>();
    let id = copy(&a, &"x".repeat(INLINE_BYTES + 1), 1);
    let r = record(&a, &id);
    copy(&b, "new", 2);
    for (db, settings) in [
        (
            &b,
            Settings {
                max_history_items: 1,
                ..Default::default()
            },
        ),
        (
            &c,
            Settings {
                history_retention_days: 1,
                ..Default::default()
            },
        ),
        (
            &d,
            Settings {
                max_text_bytes: 4096,
                ..Default::default()
            },
        ),
    ] {
        assert_eq!(
            db.apply_record(&r, None, &settings).unwrap().change,
            Applied::Ignored
        );
        assert!(knows(&db.sync_have().unwrap(), stamp(&r.copy).unwrap()));
    }
    pin(&a, &id, true);
    assert_eq!(apply(&c, &record(&a, &id)), Applied::NeedContent);
}

#[test]
fn undecodable_image_keeps_original_and_acknowledges_copy() {
    let [a, b] = devices::<2>();
    let mut item = test_item("broken", b"broken image", 1, false, None);
    item.content_type = ContentType::Image;
    a.insert(&item, 100).unwrap();
    transfer(&a, &b);
    let stored = b.read_item(&only(&b), true).unwrap().unwrap();
    assert_eq!(stored.content, item.content);
    assert_eq!(stored.thumbnail, Some(Vec::new()));
    assert!(send(&a, &b, usize::MAX, &Settings::default()).is_empty());
}

#[test]
fn unsyncable_file_names_stay_local_on_pairing_and_recapture() {
    let mut db = empty();
    let paths = encode_file_paths(&["/".into()]);
    let mut old = test_item("old", paths.as_bytes(), 1, true, Some(1));
    old.content_type = ContentType::Files;
    db.insert(&old, 100).unwrap();
    db.conn
        .execute("UPDATE clips SET local_only=0 WHERE id='old'", [])
        .unwrap();
    join(&mut db, 0, &roster(2));
    assert_eq!(db.set_sync_favorites(true).unwrap(), 1);
    assert_eq!(db.get_by_id("old").unwrap().unwrap().local_only, Some(true));

    let path = if cfg!(windows) { r"C:\" } else { r"/a\b" };
    let paths = encode_file_paths(&["valid".into(), path.into()]);
    let mut item = test_item("new", paths.as_bytes(), 2, false, None);
    item.content_type = ContentType::Files;
    db.insert(&item, 100).unwrap();
    assert_eq!(db.insert(&item, 100).unwrap().0.as_deref(), Some("new"));
    let saved = db.get_by_id("new").unwrap().unwrap();
    assert_eq!(saved.content, item.content);
    assert_eq!(saved.local_only, Some(true));
    assert!(snapshots(&db).is_empty());
    assert!(metadata::pending(&db.conn).unwrap().is_empty());
}

#[tokio::test]
async fn file_metadata_is_committed_only_for_the_same_copy() {
    let [a, b] = devices::<2>();
    let paths = encode_file_paths(&["gone".into()]);
    let mut item = test_item("files", paths.as_bytes(), 1, true, Some(1));
    item.content_type = ContentType::Files;
    a.insert(&item, 100).unwrap();
    let pending = record(&a, "files");
    let changes = a.export_changes(&Have::new(), true, true).unwrap();
    assert!(changes.records.is_empty());
    assert!(!changes.covers.contains(stamp(&pending.copy).unwrap().seq));
    let job = metadata::pending(&a.conn).unwrap().pop().unwrap();
    a.insert(&item, 100).unwrap();
    job.read().commit(&a.conn).unwrap();
    assert!(record(&a, "files").files.is_empty());
    finish_metadata(&a).await;
    transfer(&a, &b);
    assert_eq!(record(&b, &only(&b)).files.len(), 1);
}

async fn finish_metadata(db: &ClipStorage) {
    let signal = std::sync::Arc::new(tokio::sync::Notify::new());
    db.watch_sync(signal.clone()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            db.take_sync_keys().unwrap();
            if snapshots(db)
                .iter()
                .all(|r| r.content_type != ContentType::Files || !r.files.is_empty())
            {
                return;
            }
            signal.notified().await;
        }
    })
    .await
    .expect("metadata worker did not finish");
}

#[tokio::test]
async fn unavailable_file_does_not_block_initial_or_imported_favorites() {
    let mut a = empty();
    let paths = encode_file_paths(&["x".repeat(5000)]);
    let mut item = test_item("old", paths.as_bytes(), 1, true, Some(1));
    item.content_type = ContentType::Files;
    a.insert(&item, 100).unwrap();
    a.create_pinned_text("text", None).unwrap();
    let exported = a.export_pinned().unwrap();
    join(&mut a, 0, &roster(2));
    a.set_sync_favorites(true).unwrap();
    let mut b = empty();
    join(&mut b, 1, &roster(2));
    b.set_sync_favorites(true).unwrap();
    assert_eq!(b.import_pinned(exported).unwrap(), (2, 0));
    for db in [&a, &b] {
        assert_eq!(
            db.export_changes(&Have::new(), true, true)
                .unwrap()
                .records
                .len(),
            1
        );
        db.take_sync_keys().unwrap();
        finish_metadata(db).await;
        let changes = db.export_changes(&Have::new(), true, true).unwrap();
        assert_eq!(changes.records.len(), 2);
        let file = changes
            .records
            .iter()
            .find(|r| r.content_type == ContentType::Files)
            .unwrap();
        assert!(file.files[0].modified.is_none());
    }
}

#[tokio::test]
async fn inaccessible_top_level_files_keep_their_positions() {
    let [a, b] = devices::<2>();
    let names = vec!["first".to_owned(), "x".repeat(5000), "last".to_owned()];
    let mut item = test_item(
        "files",
        encode_file_paths(&names).as_bytes(),
        1,
        false,
        None,
    );
    item.content_type = ContentType::Files;
    a.insert(&item, 100).unwrap();
    finish_metadata(&a).await;
    transfer(&a, &b);
    let files = record(&b, &only(&b)).files;
    assert_eq!(
        files.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
        names
    );
    assert_eq!(
        (files[1].bytes, files[1].modified, files[1].directory),
        (0, None, false)
    );
}

#[tokio::test]
async fn remote_files_never_become_paths_even_after_leave_or_undo() {
    let [a, mut b, c] = devices::<3>();
    let path = temp_db_path("source");
    std::fs::write(&path, b"123").unwrap();
    let paths = vec![
        path.to_str().unwrap().into(),
        path.parent().unwrap().to_str().unwrap().into(),
        path.with_extension("gone").to_str().unwrap().into(),
    ];
    let mut item = test_item(
        "files",
        encode_file_paths(&paths).as_bytes(),
        1,
        false,
        None,
    );
    item.content_type = ContentType::Files;
    a.insert(&item, 100).unwrap();
    c.insert(&item, 100).unwrap();
    finish_metadata(&a).await;
    finish_metadata(&c).await;
    std::fs::remove_file(&path).unwrap();
    let r = record(&a, "files");
    assert_ne!(record(&c, "files").key, r.key);
    assert!(!json(&r).unwrap().contains(&paths[0]));
    assert_eq!(r.files[0].bytes, 3);
    assert!(r.files[1].directory);
    assert!(r.files[2].modified.is_none());
    transfer(&a, &b);
    let id = only(&b);
    assert_eq!(b.remote_files(&id).unwrap().unwrap(), r.files);
    assert_eq!(
        b.read_item(&id, true).unwrap().unwrap().content,
        filenames(&r.files).unwrap()
    );
    let mut forged = r.clone();
    let copy = forged.copy.as_mut().unwrap();
    copy.value.device = "1".into();
    copy.stamp.time += 1;
    assert!(b.apply_record(&forged, None, &Settings::default()).is_err());
    let detail = b.get_detail(&id).unwrap().unwrap();
    assert!(detail.file_paths.is_empty());
    assert_eq!(detail.remote_files.unwrap().len(), 3);
    assert!(b.get_for_merge(&id, 1024).is_err());
    assert!(b.get_by_id(&id).is_err());
    b.delete(&id).unwrap();
    transfer(&b, &a);
    assert_eq!(
        a.source_paths(&r.key, true, true).unwrap().unwrap().len(),
        3
    );
    b.undo_delete(&id, 100).unwrap();
    transfer(&b, &a);
    assert_eq!(
        a.source_paths(&r.key, true, true).unwrap().unwrap().len(),
        3
    );
    assert_eq!(record(&b, &id).files, r.files);
    assert!(b.source_paths(&r.key, true, true).unwrap().is_none());
    transfer(&b, &c);
    assert_eq!(ids(&c).len(), 2);
    pin(&b, &id, true);
    b.create_pinned_text("available", None).unwrap();
    assert!(crate::paste::select_previous(&b.previous_candidates().unwrap()).is_none());
    let export = temp_db_path("skip-remote");
    assert_eq!(b.export_pinned_to(&export).unwrap(), (1, 1));
    std::fs::remove_file(export).unwrap();
    b.leave_group().unwrap();
    assert!(b.get_by_id(&id).is_err());
}

#[test]
fn restore_renumbers_local_changes_and_preserves_unknown_intervals() {
    let [a, b] = devices::<2>();
    let first = copy(&a, "alive", 1);
    let removed = copy(&a, "gone", 2);
    a.batch_delete(&[removed]).unwrap();
    copy(&b, "foreign", 3);
    transfer(&b, &a);
    let before = record(&a, &first);
    let mut have = Have::new();
    have.insert("0".into(), Ranges::up_to(50));
    a.save_peer_have("1", &have, true, Some(0)).unwrap();
    let after = record(&a, &first);
    assert_eq!(
        stamp(&before.copy).unwrap().time,
        stamp(&after.copy).unwrap().time
    );
    assert!(stamp(&after.copy).unwrap().seq > 50);
    assert!(!a.sync_have().unwrap()["0"].contains(30));
    let changes = a.export_changes(&have, true, false).unwrap();
    assert!(changes
        .records
        .iter()
        .any(|r| r.deleted.as_ref().is_some_and(|d| d.stamp.seq > 50)));
    assert!(changes
        .records
        .iter()
        .any(|r| stamp(&r.copy).is_some_and(|s| s.device == "1" && s.seq == 1)));
    assert!(!changes.covers.contains(30));
}

#[test]
fn initial_favorites_preserve_remote_order_then_append_local() {
    let [a, mut b] = devices::<2>();
    b.leave_group().unwrap();
    b.create_pinned_text("local", None).unwrap();
    a.create_pinned_text("remote", None).unwrap();
    join(&mut b, 1, &roster(2));
    b.begin_sync_favorites().unwrap();
    transfer(&a, &b);
    b.finish_sync_favorites().unwrap();
    let items = b.get_pinned_clip_previews(10).unwrap();
    assert_eq!(items[0].preview_content, b"remote");
    assert_eq!(items[1].preview_content, b"local");
}

#[test]
fn concurrent_deletions_keep_both_witnesses_and_break_clock_ties_by_device() {
    let [mut a, mut b, c] = devices::<3>();
    let id = copy(&a, "value", 1);
    transfer(&a, &b);
    transfer(&a, &c);
    let other = only(&b);
    let third = only(&c);
    for db in [&a, &b, &c] {
        observe(&db.conn, test_clock(0)).unwrap();
    }
    pin(&a, &id, true);
    pin(&c, &third, true);
    a.delete(&id).unwrap();
    b.delete(&other).unwrap();
    transfer(&b, &a);
    assert_eq!(deletions(&a.conn).unwrap().len(), 2);
    transfer(&a, &c);
    assert!(pinned(&record(&c, &third)));
    transfer(&c, &a);
    transfer(&a, &b);
    assert!(pinned(&record(&b, &only(&b))));
}

#[test]
fn failed_unpin_rolls_back_sequences_together_with_clips() {
    let [db] = devices::<1>();
    let a = db.create_pinned_text("a", None).unwrap().id;
    let b = db.create_pinned_text("b", None).unwrap().id;
    let have = db.sync_have().unwrap();
    assert!(db.batch_update_pin(&[a, b], false, 1).is_err());
    assert_eq!(db.sync_have().unwrap(), have);
    assert_eq!(db.usage().unwrap().pinned, 2);
}

#[test]
fn undoing_and_clearing_history_does_not_cancel_an_unseen_favorite() {
    let [a, mut b] = devices::<2>();
    let id = copy(&a, "shared", 1);
    transfer(&a, &b);
    pin(&a, &id, true);
    let favorite = record(&a, &id);
    observe(&b.conn, stamp(&favorite.pin).unwrap().time).unwrap();
    let other = only(&b);
    b.delete(&other).unwrap();
    b.undo_delete(&other, 100).unwrap();
    b.clear_non_pinned().unwrap();

    transfer(&a, &b);
    transfer(&b, &a);
    assert_eq!(record(&a, &id).pin, favorite.pin);
    assert_eq!(record(&b, &only(&b)).pin, favorite.pin);
}

#[test]
fn clearing_a_recopy_does_not_acknowledge_the_original_edit_for_a_third_peer() {
    let [a, b, c] = devices::<3>();
    let id = copy(&a, "old", 1);
    a.update_text_content(&id, "edited").unwrap();
    let edited = record(&a, &id);
    transfer(&a, &b);
    copy(&b, "edited", 2);
    b.clear_non_pinned().unwrap();

    transfer(&b, &c);
    assert!(!knows(
        &c.sync_have().unwrap(),
        stamp(&edited.copy).unwrap()
    ));
    transfer(&a, &c);
    assert_eq!(record(&c, &only(&c)), edited);
}

#[test]
fn joining_with_a_label_in_the_baseline_still_receives_the_merged_favorite() {
    let [a, b, c] = devices::<3>();
    let id = copy(&a, "shared", 1);
    transfer(&a, &b);
    a.set_clip_label(&id, Some("title".into())).unwrap();
    c.adopt_have(&a.sync_have().unwrap()).unwrap();
    pin(&b, &only(&b), true);
    transfer(&b, &c);
    assert!(record(&c, &only(&c)).label.is_none());
    transfer(&b, &a);

    let merged = record(&a, &id);
    let have = c.sync_have().unwrap();
    assert!(stamps(&merged).all(|s| knows(&have, s)));
    let changes = a.export_changes(&have, true, false).unwrap();
    assert_eq!(changes.records.as_slice(), std::slice::from_ref(&merged));
    assert!(a
        .export_changes(&have, false, false)
        .unwrap()
        .records
        .is_empty());
    assert_eq!(apply(&c, &merged), Applied::Updated(only(&c)));
    assert_eq!(record(&c, &only(&c)), merged);
    transfer(&a, &c);
    assert!(a
        .export_changes(&c.sync_have().unwrap(), true, false)
        .unwrap()
        .records
        .is_empty());
}

#[test]
fn a_lost_newer_label_does_not_hide_a_retained_label_on_an_unseen_favorite() {
    let [mut a, b, c] = devices::<3>();
    let id = copy(&a, "shared", 1);
    transfer(&a, &b);
    transfer(&a, &c);
    b.set_clip_label(&only(&b), Some("retained".into()))
        .unwrap();
    transfer(&b, &a);
    a.set_clip_label(&id, Some("deleted".into())).unwrap();
    a.delete(&id).unwrap();
    pin(&c, &only(&c), true);
    transfer(&c, &a);
    transfer(&c, &b);
    transfer(&b, &a);
    assert_eq!(
        record(&a, &only(&a)).label.unwrap().value.as_deref(),
        Some("retained")
    );
}

struct Random(u64);
impl Random {
    fn pick(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as usize % n
    }
}

fn snapshots(db: &ClipStorage) -> Vec<Record> {
    db.conn
        .prepare("SELECT state FROM sync_stamps")
        .unwrap()
        .query_map([], |r| parse(r.get_ref(0)?.as_str()?))
        .unwrap()
        .collect::<Result<_>>()
        .unwrap()
}

#[derive(Default, Debug)]
struct Expected {
    copy: Option<Stamp>,
    pin: Option<Stamped<Option<i32>>>,
    deleted: Option<Stamp>,
    seen: Option<Stamp>,
}

#[derive(Default)]
struct Replay {
    key: Option<String>,
    previous: Vec<String>,
    log: String,
}

impl Replay {
    fn capture(&mut self, db: &[ClipStorage], operation: impl FnOnce() -> String) {
        let Some(key) = self.key.as_deref() else {
            return;
        };
        use std::fmt::Write;
        writeln!(self.log, "{}", operation()).unwrap();
        for (i, device) in db.iter().enumerate() {
            let current = snapshot(device, key);
            if let Some(before) = self.previous.get_mut(i) {
                if *before != current {
                    writeln!(self.log, "  {i} before {before}\n  {i} after  {current}").unwrap();
                    *before = current;
                }
            } else {
                writeln!(self.log, "  {i} initial {current}").unwrap();
                self.previous.push(current);
            }
        }
    }

    fn delivery(
        &mut self,
        db: &[ClipStorage],
        operation: impl FnOnce() -> String,
        records: &[Record],
        limit: usize,
    ) {
        let Some(key) = self.key.as_deref() else {
            return;
        };
        let mut description = operation();
        for (index, record) in records
            .iter()
            .enumerate()
            .filter(|(_, r)| key.is_empty() || r.key == key)
        {
            let action = if index < limit { "sent" } else { "interrupted" };
            description.push_str(&format!(" {action}[{index}]={}", json(record).unwrap()));
        }
        self.capture(db, || description);
    }
}

fn snapshot(db: &ClipStorage, key: &str) -> String {
    let have = if db.paired {
        json(&db.sync_have().unwrap()).unwrap()
    } else {
        "unpaired".into()
    };
    db.conn.query_row(
        "SELECT
         (SELECT json_group_array(json_object('id',id,'key',sync_key,'text',CAST(content AS TEXT),
                 'label',label,'pinned',is_pinned,'order',pin_order,'copied_at',copied_at,
                 'timestamp',timestamp,'source',source_device_id))
          FROM clips WHERE sync_key=?1 OR ?1='' OR ?2),
         (SELECT json_group_array(json_object('state',json(state),'authored',json(authored)))
          FROM sync_stamps WHERE key=?1 OR ?1=''),
         (SELECT json_group_array(json_object('key',key,'state',json(state),'updated',updated))
          FROM sync_cleared WHERE key=?1 OR ?1=''),
         (SELECT json_group_array(json(state)) FROM sync_deleted
          WHERE json_extract(state,'$.key')=?1 OR ?1=''),
         (SELECT excluded FROM sync_identity)",
        params![key, !db.paired],
        |row| {
            let clips: String = row.get(0)?;
            let stamps: String = row.get(1)?;
            let cleared: String = row.get(2)?;
            let deleted: String = row.get(3)?;
            let excluded: Option<String> = row.get(4)?;
            Ok(format!(
                "clips={clips} sync_stamps={stamps} sync_cleared={cleared} sync_deleted={deleted} have={have} excluded={excluded:?}"
            ))
        }
    ).unwrap()
}

type Failure = (String, String);

fn simulate(seed: u64, n: usize, trace: &mut Replay) -> std::result::Result<(), Failure> {
    let mut rng = Random(seed);
    let settings = Settings::default();
    let mut db = (0..n).map(|_| empty()).collect::<Vec<_>>();
    let mut active = (0..n - 1).collect::<Vec<_>>();
    let mut group = roster(n - 1);
    for &i in &active {
        join(&mut db[i], i, &group);
        db[i].set_sync_favorites(true).unwrap();
        observe(&db[i].conn, test_clock(0)).unwrap();
        copy(&db[i], "shared", 1);
    }
    trace.capture(&db, || "initial copies".into());
    let mut baseline = vec![Have::new(); n];
    let mut cleared = vec![BTreeMap::<String, Stamp>::new(); n];
    let add = 2 + rng.pick(5);
    let remove = 24 + rng.pick(10);
    for step in 0..40 {
        let who = active[rng.pick(active.len())];
        if step == add {
            group = roster(n);
            for &i in &active {
                db[i].merge_group(&group).unwrap();
            }
            join(&mut db[n - 1], n - 1, &group);
            baseline[n - 1] = db[who].sync_have().unwrap();
            db[n - 1].adopt_have(&baseline[n - 1]).unwrap();
            db[n - 1].set_sync_favorites(true).unwrap();
            let initial = db[who]
                .export_changes(&baseline[n - 1], true, true)
                .unwrap();
            for r in &initial.records {
                db[n - 1].apply_record(r, None, &settings).unwrap();
            }
            active.push(n - 1);
            trace.delivery(
                &db,
                || format!("{step}: join {} via {who}", n - 1),
                &initial.records,
                usize::MAX,
            );
            continue;
        }
        if step == remove && seed.is_multiple_of(2) {
            group.members[who].changed = 2;
            group.members[who].removed = true;
            let kept = ids(&db[who]);
            for &i in &active {
                db[i].merge_group(&group).unwrap();
            }
            trace.capture(&db, || format!("{step}: remove {who}"));
            assert_eq!(kept, ids(&db[who]));
            active.retain(|i| *i != who);
            continue;
        }
        let other = active
            .iter()
            .copied()
            .filter(|i| *i != who)
            .nth(rng.pick(active.len() - 1))
            .unwrap();
        let rows = ids(&db[who]);
        let op = rng.pick(14);
        let index = rng.pick(rows.len().max(1));
        let text = format!("text-{}", rng.pick(6));
        let local = &db[who];
        let target = if trace.key.is_some() && !rows.is_empty() && (2..=7).contains(&op) {
            Some(record(local, &rows[index]).key)
        } else {
            None
        };
        observe(&local.conn, test_clock(step as i64 + 1)).unwrap();
        match op {
            9..=13 => {
                let limit = if op < 12 { usize::MAX } else { rng.pick(3) };
                let records = send(local, &db[other], limit, &settings);
                trace.delivery(
                    &db,
                    || format!("{step}: {who} -> {other} limit={limit}"),
                    &records,
                    limit,
                );
                if op == 10 {
                    let records = send(&db[other], local, limit, &settings);
                    trace.delivery(&db, || format!("{step}: {other} -> {who}"), &records, limit);
                }
                continue;
            }
            8 => {
                for r in snapshots(local) {
                    if !pinned(&r) {
                        if let Some(c) = r.copy {
                            cleared[who].insert(r.key, c.stamp);
                        }
                    }
                }
                local.clear_non_pinned().unwrap();
            }
            0 | 1 => {
                copy(local, &text, step as i64 + 2);
            }
            _ if rows.is_empty() => {
                copy(local, &text, step as i64 + 2);
            }
            _ => {
                let id = &rows[index];
                match op {
                    2 => {
                        let item = local.get_by_id(id).unwrap().unwrap();
                        copy(
                            local,
                            std::str::from_utf8(&item.content).unwrap(),
                            step as i64 + 2,
                        );
                    }
                    3 | 4 => {
                        db[who].delete(id).unwrap();
                        if op == 4 {
                            trace
                                .capture(&db, || format!("{step}: device {who} delete {target:?}"));
                            db[who].undo_delete(id, 100).unwrap();
                        }
                    }
                    5 => pin(local, id, !pinned(&record(local, id))),
                    6 => {
                        local
                            .set_clip_label(id, Some(format!("tag-{step}")))
                            .unwrap();
                    }
                    7 => {
                        assert!(local
                            .update_text_content(id, &format!("edit-{step}"))
                            .unwrap());
                    }
                    _ => unreachable!(),
                }
            }
        }
        trace.capture(&db, || {
            let action = match op {
                8 => "clear",
                0 | 1 => return format!("{step}: device {who} copy {text}"),
                _ if rows.is_empty() => return format!("{step}: device {who} copy {text}"),
                2 => "recopy",
                3 => "delete",
                4 => "undo",
                5 => "toggle pin",
                6 => "label",
                7 => "edit",
                _ => unreachable!(),
            };
            format!("{step}: device {who} {action} row={index} key={target:?}")
        });
    }

    let mut expected = BTreeMap::<String, Expected>::new();
    for &i in &active {
        for r in snapshots(&db[i]) {
            let entry = expected.entry(r.key).or_default();
            entry.copy = entry.copy.take().max(r.copy.map(|c| c.stamp));
            if stamp(&entry.pin) < stamp(&r.pin) {
                entry.pin = r.pin;
            }
        }
        let mut floors = db[i]
            .conn
            .prepare("SELECT key,state FROM sync_cleared")
            .unwrap();
        for row in floors
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    parse::<Floor>(row.get_ref(1)?.as_str()?)?,
                ))
            })
            .unwrap()
        {
            let (key, floor) = row.unwrap();
            let entry = expected.entry(key).or_default();
            entry.deleted = entry.deleted.take().max(floor.deletion);
            entry.seen = entry.seen.take().max(floor.seen_pin);
        }
    }
    let mut pending = None;
    for round in 0..6 {
        pending = None;
        for &i in &active {
            for &j in &active {
                if i != j {
                    let records = send(&db[i], &db[j], usize::MAX, &settings);
                    if let Some(r) = records.first() {
                        pending = Some(r.key.clone());
                    }
                    trace.delivery(
                        &db,
                        || format!("round {round}: {i} -> {j}"),
                        &records,
                        usize::MAX,
                    );
                }
            }
        }
        if pending.is_none() {
            break;
        }
    }
    if let Some(key) = pending {
        return Err((key, "not converged".into()));
    }
    let mut favorites = None;
    for &i in &active {
        let mut unique = BTreeSet::new();
        let mut actual = BTreeSet::new();
        let mut pinned_items = BTreeMap::new();
        for id in ids(&db[i]) {
            let item = db[i].get_by_id(&id).unwrap().unwrap();
            let r = record(&db[i], &id);
            if !unique.insert(item.content.clone()) || !actual.insert(r.key.clone()) {
                return Err((r.key, format!("duplicate on {i}")));
            }
            if r.hash != hash_bytes(&item.content) {
                return Err((r.key, format!("hash mismatch on {i}")));
            }
            let e = &expected[&r.key];
            if item.is_pinned {
                pinned_items.insert(r.key.clone(), (item.content, item.label, item.pin_order));
                if stamp(&r.pin) <= e.seen.as_ref() {
                    return Err((r.key, format!("deleted favorite on {i}")));
                }
            } else {
                if stamp(&r.copy) <= e.deleted.as_ref() {
                    return Err((r.key, format!("deleted row on {i}")));
                }
                if stamp(&r.copy) <= cleared[i].get(&r.key) {
                    return Err((r.key, format!("cleared row on {i}")));
                }
            }
        }
        let reference = favorites.get_or_insert_with(|| pinned_items.clone());
        if let Some(key) = reference
            .keys()
            .chain(pinned_items.keys())
            .find(|k| reference.get(*k) != pinned_items.get(*k))
        {
            return Err((
                key.clone(),
                format!(
                    "favorites on {} vs {i}: {:?} vs {:?}",
                    active[0],
                    reference.get(key),
                    pinned_items.get(key)
                ),
            ));
        }
        for (key, e) in &expected {
            let is_pin = e
                .pin
                .as_ref()
                .is_some_and(|p| p.value.is_some() && Some(&p.stamp) > e.seen.as_ref());
            let history = e.copy.as_ref().is_some_and(|c| {
                Some(c) > e.deleted.as_ref()
                    && Some(c) > cleared[i].get(key)
                    && !knows(&baseline[i], c)
            });
            if (is_pin || history) && !actual.contains(key) {
                let reason = format!(
                    "missing on {i}, pin={is_pin}, history={history}, expected={e:?}, baseline={:?}, cleared={:?}",
                    baseline[i], cleared[i].get(key)
                );
                return Err((key.clone(), reason));
            }
        }
    }
    simulate_labeled_recopy(&mut rng, trace)
}

fn simulate_labeled_recopy(
    rng: &mut Random,
    trace: &mut Replay,
) -> std::result::Result<(), Failure> {
    let mut db = devices::<3>();
    let a = rng.pick(3);
    let b = (a + 1 + rng.pick(2)) % 3;
    let c = 3 - a - b;
    let id = db[a]
        .create_pinned_text("X", Some("工作".into()))
        .unwrap()
        .id;
    let stale = record(&db[a], &id);
    transfer(&db[a], &db[b]);
    transfer(&db[a], &db[c]);
    pin(&db[b], &only(&db[b]), false);
    db[b].clear_non_pinned().unwrap();
    if rng.pick(2) == 0 {
        transfer(&db[b], &db[a]);
    }
    copy(&db[b], "X", 3);
    trace.capture(&db, || format!("{a} favorite, {b} unpin, clear and recopy"));
    for _ in 0..3 {
        transfer(&db[b], &db[a]);
        transfer(&db[a], &db[b]);
    }
    let key = record(&db[a], &only(&db[a])).key;
    if key != record(&db[b], &only(&db[b])).key {
        return Err((key, "different keys after recopy".into()));
    }
    let who = if rng.pick(2) == 0 { a } else { b };
    let deleted = only(&db[who]);
    db[who].delete(&deleted).unwrap();
    for _ in 0..3 {
        for from in [who, c, a, b] {
            for to in [a, b, c] {
                if from != to {
                    transfer(&db[from], &db[to]);
                }
            }
        }
    }
    for device in &db {
        apply(device, &stale);
        if !ids(device).is_empty() {
            return Err((key, format!("delete by {who} left a copy")));
        }
    }
    for from in [a, b, c] {
        for to in [a, b, c] {
            if from != to && !send(&db[from], &db[to], usize::MAX, &Settings::default()).is_empty()
            {
                return Err((key, format!("pending {from} -> {to} after delete by {who}")));
            }
        }
    }
    Ok(())
}

fn run_seed(seed: u64, n: usize, trace: &mut Replay) -> std::result::Result<(), Failure> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| simulate(seed, n, trace)))
        .unwrap_or_else(|cause| {
            let reason = cause
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| cause.downcast_ref::<&str>().copied())
                .unwrap_or("unexpected panic");
            Err((trace.key.clone().unwrap_or_default(), reason.to_owned()))
        })
}

#[test]
fn multi_device_convergence() {
    use std::fmt::Write;
    let groups = [(3, 0), (3, 80), (4, 160), (4, 240)].map(|(n, start)| {
        std::thread::spawn(move || {
            let mut failures = vec![];
            for seed in start..start + 80 {
                if let Err((key, reason)) = run_seed(seed, n, &mut Replay::default()) {
                    failures.push((seed, n, key, reason));
                }
            }
            failures
        })
    });
    let failures = groups
        .into_iter()
        .flat_map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    if failures.is_empty() {
        return;
    }
    let mut report = String::new();
    for (seed, n, key, _) in &failures {
        writeln!(report, "seed={seed} devices={n} key={key}").unwrap();
    }
    for (seed, n, key, reason) in failures.iter().take(2) {
        let mut trace = Replay {
            key: Some(key.clone()),
            ..Default::default()
        };
        let result = run_seed(*seed, *n, &mut trace);
        writeln!(
            report,
            "seed={seed} devices={n} key={key} {reason} replay={result:?}\n{}",
            trace.log
        )
        .unwrap();
        for (i, state) in trace.previous.iter().enumerate() {
            writeln!(report, "  {i} final {state}").unwrap();
        }
    }
    panic!("{report}");
}

#[test]
fn recopy_deleted_before_reconnect_still_removes_the_old_favorite() {
    let [a, mut b] = devices::<2>();
    a.create_pinned_text("X", Some("工作".into())).unwrap();
    transfer(&a, &b);
    pin(&b, &only(&b), false);
    b.clear_non_pinned().unwrap();
    let id = copy(&b, "X", 2);
    b.delete(&id).unwrap();
    transfer(&b, &a);
    assert!(ids(&a).is_empty());
}

#[test]
fn one_history_does_not_join_two_differently_labeled_favorites() {
    let [a, b, c] = devices::<3>();
    a.create_pinned_text("X", Some("工作".into())).unwrap();
    c.create_pinned_text("X", Some("生活".into())).unwrap();
    copy(&b, "X", 1);
    transfer(&b, &a);
    transfer(&b, &c);
    for _ in 0..3 {
        transfer(&a, &b);
        transfer(&c, &b);
        transfer(&b, &a);
        transfer(&b, &c);
    }
    for db in [&a, &b, &c] {
        let labels = ids(db)
            .iter()
            .map(|id| db.get_by_id(id).unwrap().unwrap().label.unwrap())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["工作", "生活"]);
    }
}

#[test]
fn concurrent_matches_of_the_same_history_keep_distinct_favorites() {
    let [a, b, c, d] = devices::<4>();
    a.create_pinned_text("X", Some("工作".into())).unwrap();
    c.create_pinned_text("X", Some("生活".into())).unwrap();
    let shared = copy(&b, "X", 1);
    let history = record(&b, &shared).key;
    transfer(&b, &d);
    transfer(&a, &b);
    transfer(&c, &d);
    for _ in 0..3 {
        transfer(&b, &d);
        transfer(&d, &b);
    }
    assert_eq!(
        keys::resolve(&b.conn, &history).unwrap(),
        keys::resolve(&d.conn, &history).unwrap()
    );
    for db in [&b, &d] {
        assert_eq!(db.usage().unwrap().pinned, 2);
    }
}

#[test]
fn old_key_accepts_in_flight_label_and_deletion_in_either_order() {
    for delete_first in [true, false] {
        let [a, b, mut c] = devices::<3>();
        let id = a.create_pinned_text("X", Some("工作".into())).unwrap().id;
        copy(&b, "X", 2);
        transfer(&b, &c);
        let other = only(&c);
        transfer(&b, &a);
        transfer(&a, &b);
        assert_eq!(record(&a, &id).key, record(&b, &only(&b)).key);
        observe(&c.conn, test_clock(0)).unwrap();
        pin(&c, &other, true);
        pin(&c, &other, false);
        c.set_clip_label(&other, Some("new".into())).unwrap();
        let late = record(&c, &other);
        assert_ne!(late.key, record(&b, &only(&b)).key);
        c.delete(&other).unwrap();
        if !delete_first {
            apply(&b, &late);
            assert_eq!(record(&b, &only(&b)).label, late.label);
        }
        transfer(&c, &b);
        apply(&b, &late);
        transfer(&b, &a);
        assert!(ids(&a).is_empty() && ids(&b).is_empty());
    }
}

#[test]
fn local_history_and_labeled_favorite_merge_in_either_direction() {
    for favorite_first in [true, false] {
        let [a, b] = devices::<2>();
        let history = copy(&a, "shared", 1);
        let pinned_id = b
            .create_pinned_text("shared", Some("name".into()))
            .unwrap()
            .id;
        if favorite_first {
            transfer(&b, &a);
        } else {
            transfer(&a, &b);
        }
        transfer(&a, &b);
        transfer(&b, &a);
        assert_eq!(only(&a), history);
        assert_eq!(only(&b), pinned_id);
        assert_eq!(record(&a, &history), record(&b, &pinned_id));
    }
}

#[test]
fn clearing_all_versions_keeps_an_older_copy_available_from_another_peer() {
    let [a, b, c] = devices::<3>();
    copy(&a, "one", 1);
    transfer(&a, &b);
    copy(&a, "one", 2);
    a.clear_non_pinned().unwrap();
    transfer(&a, &c);
    transfer(&b, &c);
    assert_eq!(record(&c, &only(&c)).inline.unwrap().text, "one");
}

#[test]
fn later_pin_can_recover_a_label_ignored_while_cleared() {
    let [a, b, c] = devices::<3>();
    let id = copy(&a, "one", 1);
    transfer(&a, &b);
    transfer(&a, &c);
    b.clear_non_pinned().unwrap();
    a.set_clip_label(&id, Some("latest".into())).unwrap();
    transfer(&a, &b);
    assert!(ids(&b).is_empty());
    pin(&c, &only(&c), true);
    transfer(&c, &b);
    transfer(&a, &b);
    assert_eq!(
        record(&b, &only(&b)).label.unwrap().value.as_deref(),
        Some("latest")
    );
}

#[test]
fn local_queue_tracks_committed_keys_and_both_sides_of_edits() {
    let [mut db, source] = devices::<2>();
    let signal = std::sync::Arc::new(tokio::sync::Notify::new());
    db.watch_sync(signal).unwrap();
    let drain = |db: &ClipStorage, n: usize| {
        let keys = db.take_sync_keys().unwrap();
        assert_eq!(keys.len(), n);
        let changes = db
            .export_selected(&Have::new(), true, false, Some(&keys))
            .unwrap();
        assert_eq!(changes.covers.last(), 0);
        assert_eq!(
            changes
                .records
                .iter()
                .map(|r| &r.key)
                .collect::<BTreeSet<_>>()
                .len(),
            n
        );
        assert!(changes.records.iter().all(|r| keys.contains(&r.key)));
    };
    let a = copy(&db, "a", 1);
    drain(&db, 1);
    assert_eq!(a, copy(&db, "a", 2));
    drain(&db, 1);
    pin(&db, &a, true);
    drain(&db, 1);
    let b = db.create_pinned_text("b", None).unwrap().id;
    drain(&db, 1);
    db.set_clip_label(&a, Some("title".into())).unwrap();
    drain(&db, 1);
    db.reorder_pinned(&a, "down").unwrap();
    drain(&db, 2);
    db.update_text_content(&a, "edited").unwrap();
    drain(&db, 2);
    db.delete(&a).unwrap();
    drain(&db, 1);
    db.undo_delete(&a, 100).unwrap();
    drain(&db, 1);
    let ids = [a, b];
    assert!(db.batch_update_pin(&ids, false, 1).is_err());
    drain(&db, 0);
    db.batch_update_pin(&ids, false, 100).unwrap();
    drain(&db, 2);
    db.batch_delete(&ids).unwrap();
    drain(&db, 2);
    source.create_pinned_text("import", None).unwrap();
    db.import_pinned(source.export_pinned().unwrap()).unwrap();
    drain(&db, 1);
    transfer(&source, &db);
    drain(&db, 0);
}

#[test]
fn joining_and_favorites_resume_after_restart() {
    let path = temp_db_path("resume");
    let mut db = ClipStorage::new(&path).unwrap();
    db.sync_secret("1", "app").unwrap();
    db.save_device_id("1").unwrap();
    db.save_group(&roster(2), true).unwrap();
    db.begin_sync_favorites().unwrap();
    db.mark_seen("0").unwrap();
    drop(db);
    let mut db = ClipStorage::new(&path).unwrap();
    db.check_sync_machine("1", "app").unwrap();
    assert_eq!(db.sync_session().unwrap(), (true, true));
    assert!(db.seen("0").unwrap().is_some());
    db.adopt_have(&Have::new()).unwrap();
    db.finish_sync_favorites().unwrap();
    assert_eq!(db.sync_session().unwrap(), (false, false));
    let mut group = roster(2);
    group.members[0].removed = true;
    db.merge_group(&group).unwrap();
    assert_eq!(db.sync_session().unwrap(), (false, false));
    db.merge_group(&group).unwrap();
    assert_eq!(db.sync_session().unwrap(), (false, false));
    drop(db);
    cleanup_db(&path);
}

#[test]
fn late_copy_cannot_revive_cleared_content_for_six_months() {
    let [a, b, c] = devices::<3>();
    copy(&a, "value", 1);
    transfer(&a, &c);
    copy(&a, "value", 2);
    transfer(&a, &b);
    b.clear_non_pinned().unwrap();
    b.conn
        .execute("UPDATE sync_cleared SET updated=unixepoch()-179*86400", [])
        .unwrap();
    initialize(&b.conn).unwrap();
    transfer(&c, &b);
    assert!(ids(&b).is_empty());
}

#[test]
fn read_only_export_uses_a_consistent_snapshot() {
    let path = temp_db_path("snapshot");
    let mut db = ClipStorage::new(&path).unwrap();
    join(&mut db, 0, &roster(2));
    copy(&db, "before", 1);
    let reader = db.sync_reader().unwrap().unwrap();
    let initial = reader.export_changes(&Have::new(), false, false).unwrap();
    copy(&db, "after", 2);
    assert_eq!(initial.records.len(), 1);
    assert_eq!(
        reader
            .export_changes(&Have::new(), false, false)
            .unwrap()
            .records,
        initial.records
    );
    drop(reader);
    assert_eq!(
        db.export_changes(&Have::new(), false, false)
            .unwrap()
            .records
            .len(),
        2
    );
    drop(db);
    cleanup_db(&path);
}
