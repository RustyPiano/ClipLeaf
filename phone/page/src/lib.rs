use std::fmt::Display;

use iroh::endpoint::ConnectionError;
use iroh::endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, RelayMode};
use js_sys::Promise;
use n0_future::time::{timeout, Duration};
use tokio::sync::Mutex;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[path = "../../protocol.rs"]
mod protocol;
use protocol::*;

#[wasm_bindgen]
pub struct Session {
    computer: String,
    credential: String,
    endpoint: Endpoint,
    connection: Connection,
}

fn error(reason: impl Display) -> JsValue {
    JsValue::from_str(&reason.to_string())
}

#[wasm_bindgen]
pub async fn connect(
    hash: String,
    phone: String,
    credential: Option<String>,
    cancel: Promise,
) -> Result<Session, JsValue> {
    let Invite { id, relay, token } = Invite::parse(&hash).map_err(error)?;
    let hello = Hello {
        phone,
        resume: credential.is_some(),
        secret: credential.unwrap_or(token),
    };
    let address = EndpointAddr::new(id).with_relay_url(relay.clone());
    let handshake = async {
        let transport = QuicTransportConfig::builder()
            .send_window(256 * 1024)
            .build();
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::custom([relay]))
            .transport_config(transport)
            .bind()
            .await
            .map_err(error)?;
        endpoint.online().await;
        let connection = endpoint.connect(address, ALPN).await.map_err(error)?;
        let (mut request, mut reply) = connection.open_bi().await.map_err(error)?;
        request
            .write_all(&serde_json::to_vec(&hello).map_err(error)?)
            .await
            .map_err(error)?;
        request.finish().map_err(error)?;
        let data = reply.read_to_end(MAX_SIGNAL).await.map_err(error)?;
        match serde_json::from_slice(&data).map_err(error)? {
            Reply::Welcome {
                computer,
                credential,
            } => Ok(Session {
                endpoint,
                connection,
                computer,
                credential,
            }),
            Reply::Refused(reason) => Err(error(reason)),
        }
    };
    tokio::select! {
        biased;
        _ = JsFuture::from(cancel) => Err(error("cancelled")),
        result = timeout(Duration::from_secs(15), handshake) => result.map_err(|_| error("timeout"))?,
    }
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(getter)]
    pub fn computer(&self) -> String {
        self.computer.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn credential(&self) -> String {
        self.credential.clone()
    }

    pub async fn open(&self, signal: bool) -> Result<Link, JsValue> {
        let (mut send, recv) = self.connection.open_bi().await.map_err(error)?;
        if signal {
            send.set_priority(2).map_err(error)?;
        }
        send.write_all(&[if signal { SIGNAL } else { TRANSFER }])
            .await
            .map_err(error)?;
        Ok(Link {
            send: Mutex::new(send),
            recv: Mutex::new(recv),
        })
    }

    pub fn close(&self, end: bool) {
        self.connection
            .close(if end { ENDED } else { 0 }.into(), b"closed");
    }

    pub async fn closed(&self) -> String {
        let reason = self.connection.closed().await;
        self.endpoint.close().await;
        if let ConnectionError::ApplicationClosed(close) = reason {
            match close.error_code.into_inner() {
                n if n == u64::from(ENDED) => return "ended".into(),
                n if n == u64::from(EXPIRED) => return "expired".into(),
                _ => {}
            }
        }
        "offline".into()
    }
}

#[wasm_bindgen]
pub struct Link {
    send: Mutex<SendStream>,
    recv: Mutex<RecvStream>,
}

#[wasm_bindgen]
impl Link {
    pub async fn write(&self, data: Vec<u8>) -> Result<(), JsValue> {
        if data.len() > MAX_SIGNAL {
            return Err(error("数据块过长"));
        }
        self.send.lock().await.write_all(&data).await.map_err(error)
    }

    pub async fn read(&self, length: usize) -> Result<Vec<u8>, JsValue> {
        if length > MAX_SIGNAL {
            return Err(error("数据块过长"));
        }
        let mut data = vec![0; length];
        self.recv
            .lock()
            .await
            .read_exact(&mut data)
            .await
            .map_err(error)?;
        Ok(data)
    }
}
