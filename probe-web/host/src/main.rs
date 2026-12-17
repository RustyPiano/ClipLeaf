use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use iroh::endpoint::{presets, Connection};
use iroh::{Endpoint, EndpointId, RelayMode, Watcher};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::time::timeout;
use url::Url;

mod direct;
#[path = "../../protocol.rs"]
mod protocol;
mod transfer;
mod web;
use protocol::*;
use transfer::{Pipe, SharedFile};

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

struct Options {
    text: Option<String>,
    file: Option<SharedFile>,
    direct: bool,
}

async fn handle(
    connection: Connection,
    pairing: Arc<Mutex<Pairing>>,
    options: Arc<Options>,
) -> Result<()> {
    if !timeout(Duration::from_secs(30), authenticate(&connection, &pairing)).await?? {
        connection.close(1u32.into(), b"denied");
        return Ok(());
    }
    if let Some(text) = &options.text {
        let mut send = connection.open_uni().await?;
        send.write_all(text.as_bytes()).await?;
        send.finish()?;
    }
    loop {
        let (send, mut recv) = connection.accept_bi().await?;
        let options = options.clone();
        tokio::spawn(async move {
            let result = async {
                let mut kind = [0];
                timeout(Duration::from_secs(15), recv.read_exact(&mut kind)).await??;
                match kind[0] {
                    SIGNAL => direct::signal(send, recv, options).await,
                    TRANSFER => {
                        Pipe::Relay(send, recv)
                            .transfer(options.file.as_ref())
                            .await
                    }
                    _ => bail!("未知流类型"),
                }
            }
            .await;
            if let Err(error) = result {
                eprintln!("中转流结束：{error:#}");
            }
        });
    }
}

async fn serve(endpoint: Endpoint, token: String, options: Arc<Options>) -> Result<()> {
    let pairing = Arc::new(Mutex::new(Pairing::Pending(token)));
    while let Some(incoming) = endpoint.accept().await {
        let pairing = pairing.clone();
        let options = options.clone();
        tokio::spawn(async move {
            let result = async { handle(incoming.await?, pairing, options).await }.await;
            if let Err(error) = result {
                eprintln!("连接结束：{error:#}");
            }
        });
    }
    bail!("iroh 已关闭")
}

#[tokio::main]
async fn main() -> Result<()> {
    log::set_logger(&direct::StunLog)?;
    log::set_max_level(log::LevelFilter::Warn);
    let mut args = std::env::args().skip(1);
    let mut port = 8080u16;
    let mut options = Options {
        text: None,
        file: None,
        direct: true,
    };
    let mut base_url = None;
    while let Some(option) = args.next() {
        if option == "--no-direct" {
            options.direct = false;
            println!("电脑已关闭直连，使用中转");
            continue;
        }
        let value = args.next().with_context(|| format!("{option} 缺少参数"))?;
        match option.as_str() {
            "--port" => port = value.parse()?,
            "--text" => {
                ensure!(value.len() <= MAX_TEXT, "文字超过 1 MiB");
                options.text = Some(value);
            }
            "--file" => options.file = Some(SharedFile::new(value.into())?),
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
        result = serve(endpoint, token, Arc::new(options)) => result,
    }
}
