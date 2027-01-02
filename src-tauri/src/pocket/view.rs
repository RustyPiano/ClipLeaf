use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct PocketRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PocketKind {
    File,
    Folder,
    Text,
    Link,
}

#[derive(Clone, Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PocketEntry {
    pub id: String,
    pub kind: PocketKind,
    pub name: String,
    pub text: Option<String>,
    pub photo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PocketNotice {
    Copied,
    CopyFailed,
    ReceiveFailed,
    Missing,
    ClosesForGood,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PocketSend {
    #[default]
    Ready,
    Sending,
    Done,
    Failed,
    Folders,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PocketTarget {
    #[default]
    None,
    Card,
    Phone,
}

#[derive(Clone, Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PocketState {
    pub revision: u32,
    pub visit: u32,
    pub shown: bool,
    pub intro: bool,
    pub from_left: bool,
    pub locale: String,
    pub area: PocketRect,
    pub entries: Vec<PocketEntry>,
    pub dragged: Vec<String>,
    pub arrival: Option<(f64, f64)>,
    pub source: Option<String>,
    pub target: PocketTarget,
    pub notice: Option<(PocketNotice, u32)>,
    pub phone: Option<String>,
    pub phone_shown: bool,
    pub send: PocketSend,
    pub progress: u8,
}

#[derive(Clone, Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PocketPicture {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub paper: bool,
}

#[derive(Clone, Debug, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase", tag = "type", content = "ids")]
#[ts(export)]
pub enum PocketAction {
    Close,
    Copy,
    Move,
    Enter,
    Leave,
    Touch,
    Cancel,
    Disable,
    Remove(Vec<String>),
    Drag(Vec<String>),
}
