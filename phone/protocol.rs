use data_encoding::BASE64URL_NOPAD;
use iroh::{EndpointId, RelayUrl};
use serde::{Deserialize, Serialize};

pub const VERSION: u8 = 1;
pub const ALPN: &[u8] = b"clipleaf/phone/1";
pub const SIGNAL: u8 = 1;
pub const TRANSFER: u8 = 2;
pub const MAX_SIGNAL: usize = 65536;
pub const ENDED: u32 = 10;
pub const EXPIRED: u32 = 11;

#[derive(Serialize, Deserialize)]
pub struct Hello {
    pub phone: String,
    pub secret: String,
    pub resume: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Welcome {
        computer: String,
        credential: String,
    },
    Refused(String),
}

#[derive(Debug)]
pub struct Invite {
    pub id: EndpointId,
    pub relay: RelayUrl,
    pub token: String,
}

impl Invite {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode(id: EndpointId, relay: &str, token: &[u8; 16]) -> String {
        let mut data = vec![VERSION];
        data.extend(id.as_bytes());
        data.extend(token);
        data.extend(relay.as_bytes());
        BASE64URL_NOPAD.encode(&data)
    }

    pub fn parse(hash: &str) -> Result<Self, &'static str> {
        if hash.is_empty() || hash.len() > 2048 {
            return Err("invalid");
        }
        let data = BASE64URL_NOPAD
            .decode(hash.as_bytes())
            .map_err(|_| "invalid")?;
        if data.len() <= 49 {
            return Err("invalid");
        }
        match data[0].cmp(&VERSION) {
            std::cmp::Ordering::Greater => return Err("reload"),
            std::cmp::Ordering::Less => return Err("update-computer"),
            std::cmp::Ordering::Equal => {}
        }
        let address = std::str::from_utf8(&data[49..]).map_err(|_| "invalid")?;
        let relay: RelayUrl = address.parse().map_err(|_| "invalid")?;
        if relay.scheme() != "https"
            || relay.host().is_none()
            || !relay.username().is_empty()
            || relay.password().is_some()
            || relay.fragment().is_some()
            || relay.query().is_some()
        {
            return Err("invalid");
        }
        let id = EndpointId::from_bytes(data[1..33].try_into().unwrap()).map_err(|_| "invalid")?;
        Ok(Self {
            id,
            relay,
            token: BASE64URL_NOPAD.encode(&data[33..49]),
        })
    }
}
