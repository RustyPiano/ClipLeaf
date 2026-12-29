use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::ranges::Ranges;
use crate::storage::ContentType;

pub const PROTOCOL: u32 = 1;
pub const INLINE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stamp {
    pub time: i64,
    pub device: String,
    pub seq: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stamped<T> {
    pub stamp: Stamp,
    pub value: T,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyInfo {
    pub copied_at: f64,
    pub device: String,
    pub source_app: Option<String>,
    pub source_url: Option<String>,
    pub has_html: bool,
    pub html_hash: Option<String>,
    pub favorite_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deletion {
    pub stamp: Stamp,
    pub seen_pin: Option<Stamp>,
    pub favorite_only: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    pub name: String,
    pub bytes: u64,
    pub modified: Option<f64>,
    pub directory: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub text: String,
    pub html: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<Stamped<String>>,
    pub content_type: ContentType,
    pub hash: String,
    pub copy: Option<Stamped<CopyInfo>>,
    pub label: Option<Stamped<Option<String>>>,
    pub pin: Option<Stamped<Option<i32>>>,
    pub deleted: Option<Deletion>,
    pub content_bytes: u64,
    pub inline: Option<Content>,
    pub files: Vec<RemoteFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub device: String,
    pub name: String,
    pub platform: String,
    pub changed: i64,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub relay: String,
    pub relay_changed: i64,
    pub members: Vec<Member>,
}

pub type Have = BTreeMap<String, Ranges>;

fn default_history() -> Option<i64> {
    Some(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Age {
    pub min: u64,
    pub max: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Message {
    Hello {
        protocol: u32,
        group: Group,
    },
    Group {
        group: Group,
    },
    Have {
        have: Have,
        #[serde(default = "default_history")]
        history_since: Option<i64>,
        #[serde(default)]
        clipboard: bool,
        favorites: bool,
        all_favorites: bool,
    },
    Changes {
        records: Vec<Record>,
        covers: Option<Ranges>,
        favorites_complete: bool,
    },
    Copied {
        record: Box<Record>,
        #[serde(default)]
        live_only: bool,
    },
    AskAge {
        key: String,
        seq: i64,
    },
    Age {
        key: String,
        seq: i64,
        millis: Option<Age>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum FetchRequest {
    Content {
        key: String,
        hash: String,
    },
    FileList {
        key: String,
        expand: bool,
    },
    File {
        key: String,
        index: usize,
        offset: u64,
        bytes: u64,
        modified: Option<f64>,
    },
}
