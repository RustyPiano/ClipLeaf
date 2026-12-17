use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};
use iroh::endpoint::{presets, Connection, RecvStream};
use iroh::{Endpoint, EndpointId, RelayMode, Watcher};
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::time::timeout;
use url::Url;

#[path = "../../protocol.rs"]
mod protocol;
mod web;
use protocol::*;

enum Pairing {
    Pending(String),
    Paired(EndpointId),
}

impl Pairing {
    fn authenticate(&mut self, peer: EndpointId, credential: &[u8]) -> &'static [u8] {
        match self {
            Self::Pending(token) if bool::from(token.as_bytes().ct_eq(credential)) => {
                *self = Self::Paired(peer);
                ACCEPTED
            }
            Self::Pending(_) => INVALID,
            Self::Paired(owner) if *owner == peer => RESUME,
            Self::Paired(_) => USED,
        }
    }
}

async fn authenticate(connection: &Connection, pairing: &Mutex<Pairing>) -> Result<bool> {
    let (mut reply, mut request) = connection.accept_bi().await?;
    let credential = request.read_to_end(64).await?;
    let result = pairing
        .lock()
        .expect("配对状态不可用")
        .authenticate(connection.remote_id(), &credential);
    reply.write_all(result).await?;
    reply.finish()?;
    if result != ACCEPTED && result != RESUME {
        ensure!(reply.stopped().await?.is_none(), "浏览器未接收拒绝消息");
        return Ok(false);
    }
    Ok(true)
}

async fn receive(mut stream: RecvStream) -> Result<String> {
    let start = Instant::now();
    let mut length = [0; 4];
    stream.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    ensure!(length <= MAX_HEADER, "文件信息过长");
    let mut header = vec![0; length];
    stream.read_exact(&mut header).await?;
    let Header { name, mime, size } = serde_json::from_slice(&header)?;
    let mut hash = Sha256::new();
    let mut received = 0u64;
    while let Some(chunk) = stream.read_chunk(64 * 1024).await? {
        received += chunk.len() as u64;
        ensure!(received <= size, "内容超过声明的大小");
        hash.update(&chunk);
    }
    ensure!(received == size, "内容不完整，收到 {received}/{size} 字节");
    let sha256 = hex::encode(hash.finalize());
    println!(
        "{}",
        json!({
            "name": name,
            "mime": mime,
            "size": received,
            "ms": start.elapsed().as_millis(),
            "sha256": sha256,
        })
    );
    Ok(sha256)
}

async fn handle(
    connection: Connection,
    pairing: Arc<Mutex<Pairing>>,
    text: Option<Arc<str>>,
) -> Result<()> {
    if !timeout(Duration::from_secs(30), authenticate(&connection, &pairing)).await?? {
        connection.close(1u32.into(), b"denied");
        return Ok(());
    }
    if let Some(text) = text {
        let mut send = connection.open_uni().await?;
        send.write_all(text.as_bytes()).await?;
        send.finish()?;
    }
    loop {
        let (mut reply, stream) = connection.accept_bi().await?;
        let digest = receive(stream).await?;
        reply.write_all(digest.as_bytes()).await?;
        reply.finish()?;
    }
}

async fn serve(endpoint: Endpoint, token: String, text: Option<Arc<str>>) -> Result<()> {
    let pairing = Arc::new(Mutex::new(Pairing::Pending(token)));
    while let Some(incoming) = endpoint.accept().await {
        let pairing = pairing.clone();
        let text = text.clone();
        tokio::spawn(async move {
            let result = async { handle(incoming.await?, pairing, text).await }.await;
            if let Err(error) = result {
                eprintln!("连接结束：{error:#}");
            }
        });
    }
    bail!("iroh 已关闭")
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mut port = 8080u16;
    let mut text = None;
    let mut base_url = None;
    while let Some(option) = args.next() {
        let value = args.next().with_context(|| format!("{option} 缺少参数"))?;
        match option.as_str() {
            "--port" => port = value.parse()?,
            "--text" => {
                ensure!(value.len() <= MAX_TEXT, "文字超过 1 MiB");
                text = Some(Arc::<str>::from(value));
            }
            "--base-url" => {
                let url = Url::parse(&value)?;
                ensure!(
                    matches!(url.scheme(), "http" | "https")
                        && url.has_host()
                        && url.fragment().is_none(),
                    "--base-url 需要不含片段的 HTTP 或 HTTPS 地址"
                );
                base_url = Some(url);
            }
            _ => bail!("未知参数 {option}"),
        }
    }

    let assets = web::load_assets()?;
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    let endpoint = Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Default)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    timeout(Duration::from_secs(90), endpoint.online())
        .await
        .context("连接中继超时")?;
    let relay = endpoint
        .home_relay_status()
        .get()
        .into_iter()
        .find(|relay| relay.is_connected())
        .context("没有可用中继")?;
    let mut random = [0; 16];
    getrandom::fill(&mut random)?;
    let token = hex::encode(random);
    web::print_invite(
        listener.local_addr()?.port(),
        base_url,
        endpoint.id(),
        relay.url(),
        &token,
    )?;
    tokio::select! {
        result = web::serve(listener, assets) => result,
        result = serve(endpoint, token, text) => result,
    }
}
