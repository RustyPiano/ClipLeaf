use super::wire::Member;
use serde::Serialize;
use ts_rs::TS;

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SyncDevice {
    pub id: String,
    pub name: String,
    #[ts(type = "\"macos\" | \"windows\" | \"linux\"")]
    pub platform: String,
    pub connected: bool,
    pub last_seen: Option<f64>,
}

impl SyncDevice {
    pub fn new(m: &Member, connected: bool, last_seen: Option<f64>) -> Self {
        Self {
            id: m.device.clone(),
            name: m.name.clone(),
            platform: m.platform.clone(),
            connected,
            last_seen,
        }
    }
}

#[derive(Clone, Serialize, TS)]
pub struct Computer {
    pub id: String,
    pub name: String,
    #[ts(type = "\"macos\" | \"windows\" | \"linux\"")]
    pub platform: String,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SyncStatus {
    #[ts(inline)]
    pub device: Computer,
    pub devices: Vec<SyncDevice>,
    pub receive_to_clipboard: Option<bool>,
    pub sync_history: bool,
    pub sync_favorites: Option<bool>,
    pub favorites: usize,
    pub kept_favorites: usize,
}

#[derive(Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PairingCode {
    pub code: String,
    pub expires_at: f64,
}

#[derive(Clone, Serialize)]
#[serde(untagged)]
pub enum Finished {
    Success { device: SyncDevice },
    Failure { error: String },
}
