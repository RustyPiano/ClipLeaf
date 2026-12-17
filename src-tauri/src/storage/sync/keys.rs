use super::*;

pub(super) fn initial(
    kind: &ContentType,
    hash: &str,
    file_device: Option<&str>,
    label: Option<&str>,
) -> Result<String> {
    Ok(hash_bytes(
        json(&(kind.as_db_value(), hash, file_device, label))?.as_bytes(),
    ))
}

pub(super) fn resolve(db: &Connection, key: &str) -> Result<String> {
    db.query_row(
        "SELECT key FROM sync_aliases WHERE alias=?1",
        [key],
        |row| row.get(0),
    )
    .optional()
    .map(|root| root.unwrap_or_else(|| key.to_owned()))
}

pub(super) fn recopy(
    db: &Connection,
    key: String,
    kind: &ContentType,
    hash: &str,
) -> Result<String> {
    let old: Option<Record> = db
        .query_row(
            "SELECT state FROM sync_stamps WHERE json_extract(state,'$.copy') IS NULL
         AND json_extract(state,'$.hash')=?1 AND json_extract(state,'$.contentType')=?2
         ORDER BY json_extract(state,'$.pin.stamp.time') DESC, key LIMIT 1",
            params![hash, kind.as_db_value()],
            |row| parse(row.get_ref(0)?.as_str()?),
        )
        .optional()?;
    if let Some(old) = old.filter(|old| old.key != key) {
        let link = link(db, &old, &key)?;
        if let Some(other) = unite(db, &link, &mut Vec::new())? {
            let mut current = state(db, &link.key)?.unwrap();
            newer(&mut current.pin, &other.pin);
            save(db, &current)?;
        }
        return Ok(link.key);
    }
    Ok(key)
}

fn ordered<'a>(r: &Record, left: &'a str, right: &'a str) -> Result<(&'a str, &'a str)> {
    let history = initial(&r.content_type, &r.hash, None, None)?;
    if (left == history, left) < (right == history, right) {
        Ok((left, right))
    } else {
        Ok((right, left))
    }
}

pub(super) fn link(db: &Connection, r: &Record, other: &str) -> Result<Record> {
    let (key, alias) = ordered(r, &r.key, other)?;
    Ok(Record {
        key: key.to_owned(),
        alias: Some(Stamped {
            stamp: tick(db, true)?,
            value: alias.to_owned(),
        }),
        content_type: r.content_type.clone(),
        hash: r.hash.clone(),
        copy: None,
        label: None,
        pin: None,
        deleted: None,
        content_bytes: 0,
        inline: None,
        files: vec![],
    })
}

pub(super) fn unite(
    db: &Connection,
    link: &Record,
    trimmed: &mut Vec<String>,
) -> Result<Option<Record>> {
    let a = resolve(db, &link.key)?;
    let source = &link.alias.as_ref().unwrap().value;
    let b = resolve(db, source)?;
    if a == b {
        return Ok(None);
    }
    let (key, alias) = ordered(link, &a, &b)?;
    let mut primary = state(db, key)?;
    let mut other = state(db, alias)?;
    for r in primary.iter().chain(&other) {
        if r.hash != link.hash || r.content_type != link.content_type {
            return Err(error("Cannot merge different content"));
        }
    }
    if source != &b && *source == initial(&link.content_type, &link.hash, None, None)? {
        if key == a {
            db.execute(
                "UPDATE sync_aliases SET key=?1,state=?2 WHERE alias=?3",
                params![key, json(link)?, source],
            )?;
            mark_dirty(db, key)?;
        }
        return Ok(None);
    }
    if other.as_ref().and_then(|r| stamp(&r.copy)) > primary.as_ref().and_then(|r| stamp(&r.copy))
        || primary.is_none()
    {
        std::mem::swap(&mut primary, &mut other);
    }
    if let Some(r) = &other {
        if r.copy.is_some() {
            let id: String =
                db.query_row("SELECT id FROM clips WHERE sync_key=?1", [&r.key], |row| {
                    row.get(0)
                })?;
            ClipStorage::delete_rows(db, std::slice::from_ref(&id))?;
            trimmed.push(id);
        }
    }
    if let Some(mut r) = primary {
        let mut authored = Ranges::default();
        let mut stmt = db.prepare("SELECT authored FROM sync_stamps WHERE key IN (?1,?2)")?;
        for ranges in stmt.query_map(params![key, alias], |row| {
            parse::<Ranges>(row.get_ref(0)?.as_str()?)
        })? {
            authored.extend(&ranges?);
        }
        db.execute("DELETE FROM sync_stamps WHERE key=?1", [alias])?;
        db.execute(
            "UPDATE clips SET sync_key=?1 WHERE sync_key=?2",
            params![key, alias],
        )?;
        key.clone_into(&mut r.key);
        save(db, &r)?;
        db.execute(
            "UPDATE sync_stamps SET authored=?1 WHERE key=?2",
            params![json(&authored)?, key],
        )?;
    }
    let mut floor = Floor::load(db, key)?;
    let prior = Floor::load(db, alias)?;
    floor.copy = floor.copy.max(prior.copy);
    floor.pin = floor.pin.max(prior.pin);
    floor.label = floor.label.max(prior.label);
    floor.deletion = floor.deletion.max(prior.deletion);
    if prior.seen_pin > floor.seen_pin {
        floor.seen_pin = prior.seen_pin;
        floor.recheck = prior.recheck;
    } else if prior.seen_pin == floor.seen_pin {
        floor.recheck = floor.recheck.max(prior.recheck);
    }
    floor.save(db, key)?;
    db.execute("DELETE FROM sync_cleared WHERE key=?1", [alias])?;
    db.execute("UPDATE sync_deleted SET state=json_set(state,'$.key',?1) WHERE json_extract(state,'$.key')=?2", params![key,alias])?;
    db.execute(
        "UPDATE sync_aliases SET key=?1 WHERE key=?2",
        params![key, alias],
    )?;
    db.execute(
        "INSERT INTO sync_aliases(alias,key,state) VALUES(?1,?2,?3)",
        params![alias, key, json(link)?],
    )?;
    mark_dirty(db, key)?;
    Ok(other)
}
