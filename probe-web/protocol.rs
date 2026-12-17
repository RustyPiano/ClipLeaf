use serde::{Deserialize, Serialize};

pub const ALPN: &[u8] = b"clipleaf/probe-web/1";
pub const MAX_HEADER: usize = 4096;
pub const MAX_TEXT: usize = 1024 * 1024;
pub const RESUME: &[u8] = b"resume";
pub const ACCEPTED: &[u8] = b"ok";
pub const INVALID: &[u8] = b"invalid";
pub const USED: &[u8] = b"used";

#[derive(Serialize, Deserialize)]
pub struct Header {
    pub name: String,
    pub mime: String,
    pub size: u64,
}
