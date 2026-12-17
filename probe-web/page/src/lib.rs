use std::fmt::Display;

use iroh::endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey};
use js_sys::{Function, Promise};
use n0_future::time::{timeout, Duration};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[path = "../../protocol.rs"]
mod protocol;
use protocol::*;

#[wasm_bindgen]
pub struct Session {
    endpoint: Endpoint,
    connection: Connection,
}

fn error(reason: impl Display) -> JsValue {
    JsValue::from_str(&reason.to_string())
}

#[wasm_bindgen]
pub async fn connect(
    id: String,
    relay: String,
    key: String,
    progress: Function,
    cancel: Promise,
    token: Option<String>,
) -> Result<Session, JsValue> {
    let id = id.parse::<EndpointId>().map_err(error)?;
    let relay = relay.parse::<RelayUrl>().map_err(error)?;
    let key = key.parse::<SecretKey>().map_err(error)?;
    let address = EndpointAddr::new(id).with_relay_url(relay.clone());
    let report = |stage: &str| progress.call1(&JsValue::UNDEFINED, &JsValue::from_str(stage));
    let handshake = async {
        let transport = QuicTransportConfig::builder()
            .send_window(256 * 1024)
            .build();
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(key)
            .relay_mode(RelayMode::custom([relay]))
            .transport_config(transport)
            .bind()
            .await
            .map_err(error)?;
        report("连接中继")?;
        endpoint.online().await;
        report("已连接中继，连接电脑")?;
        let connection = endpoint.connect(address, ALPN).await.map_err(error)?;
        report("已连接电脑，验证口令")?;
        let (mut request, mut reply) = connection.open_bi().await.map_err(error)?;
        let credential = match &token {
            Some(value) => value.as_bytes(),
            None => RESUME,
        };
        request.write_all(credential).await.map_err(error)?;
        request.finish().map_err(error)?;
        match reply.read_to_end(32).await.map_err(error)?.as_slice() {
            ACCEPTED | RESUME => Ok(Session {
                endpoint,
                connection,
            }),
            INVALID => Err(error("口令错误")),
            USED => Err(error("口令已使用")),
            _ => Err(error("电脑返回了未知的认证结果")),
        }
    };
    tokio::select! {
        biased;
        _ = JsFuture::from(cancel) => Err(error("重新拨号")),
        result = timeout(Duration::from_secs(60), handshake) => result.map_err(|_| error("超时"))?,
    }
}

#[wasm_bindgen]
impl Session {
    pub async fn open(&self, signal: bool) -> Result<Link, JsValue> {
        let (mut send, recv) = self.connection.open_bi().await.map_err(error)?;
        send.write_all(&[if signal { SIGNAL } else { TRANSFER }])
            .await
            .map_err(error)?;
        Ok(Link {
            send: Mutex::new(send),
            recv: Mutex::new(recv),
        })
    }

    pub fn close(&self) {
        self.connection.close(0u32.into(), b"reconnect");
    }

    pub async fn receive(&self) -> Result<String, JsValue> {
        let mut stream = self.connection.accept_uni().await.map_err(error)?;
        let text = stream.read_to_end(MAX_TEXT).await.map_err(error)?;
        String::from_utf8(text).map_err(error)
    }

    pub async fn closed(&self) -> String {
        let reason = self.connection.closed().await;
        self.endpoint.close().await;
        reason.to_string()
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

#[wasm_bindgen]
#[derive(Default)]
pub struct Checksum(Sha256);

#[wasm_bindgen]
impl Checksum {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, chunk: &[u8]) {
        self.0.update(chunk);
    }

    pub fn finish(self) -> String {
        hex::encode(self.0.finalize())
    }
}
