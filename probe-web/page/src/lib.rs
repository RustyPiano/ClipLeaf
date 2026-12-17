use std::fmt::Display;

use iroh::endpoint::{presets, Connection, QuicTransportConfig};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey};
use js_sys::{Function, Uint8Array};
use n0_future::time::{timeout, Duration};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::Blob;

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
    timeout(Duration::from_secs(60), handshake)
        .await
        .map_err(|_| error("超时"))?
}

#[wasm_bindgen]
impl Session {
    pub async fn send(
        &self,
        data: Blob,
        name: String,
        mime: String,
        progress: Function,
    ) -> Result<String, JsValue> {
        let size = data.size() as u64;
        let header = serde_json::to_vec(&Header { name, mime, size }).map_err(error)?;
        if header.len() > MAX_HEADER {
            return Err(error("文件名或类型过长"));
        }

        let (mut stream, mut reply) = self.connection.open_bi().await.map_err(error)?;
        stream
            .write_all(&(header.len() as u32).to_be_bytes())
            .await
            .map_err(error)?;
        stream.write_all(&header).await.map_err(error)?;

        let mut buffer = vec![0; 64 * 1024];
        let mut offset = 0;
        while offset < size {
            let end = size.min(offset + buffer.len() as u64);
            let chunk = data.slice_with_f64_and_f64(offset as f64, end as f64)?;
            let bytes = Uint8Array::new(&JsFuture::from(chunk.array_buffer()).await?);
            let part = &mut buffer[..(end - offset) as usize];
            if bytes.length() as usize != part.len() {
                return Err(error("文件读取不完整"));
            }
            bytes.copy_to(part);
            stream.write_all(part).await.map_err(error)?;
            offset = end;
            progress.call1(&JsValue::UNDEFINED, &JsValue::from_f64(offset as f64))?;
        }
        stream.finish().map_err(error)?;
        let digest = reply.read_to_end(64).await.map_err(error)?;
        if digest.len() != 64 {
            return Err(error("电脑未确认接收"));
        }
        String::from_utf8(digest).map_err(error)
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
