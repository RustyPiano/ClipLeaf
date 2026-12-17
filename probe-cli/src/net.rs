use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use iroh::defaults::prod;
use iroh::endpoint::{presets, Builder, Connection, ConnectionError};
use iroh::tls::{default_provider, CaTlsConfig};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, SecretKey, Watcher};
use sha2::{Digest, Sha256};
use tokio::time::{sleep_until, timeout, timeout_at, Instant};

const ALPN: &[u8] = b"clipleaf/probe/0";
const RELAYS: [(&str, &str); 4] = [
    ("use1", prod::NA_EAST_RELAY_HOSTNAME),
    ("usw1", prod::NA_WEST_RELAY_HOSTNAME),
    ("euc1", prod::EU_RELAY_HOSTNAME),
    ("aps1", prod::AP_RELAY_HOSTNAME),
];
const CONNECT_BUDGET: Duration = Duration::from_secs(90);
const RELAY_LIMIT: usize = 2_000_000;
const MAX_MESSAGE: usize = 20_000_000;

pub type Log = dyn Fn(String) + Send + Sync;

fn parse_code(code: &str) -> Result<(SecretKey, RelayUrl)> {
    let code = code.trim();
    let (key, name) = code.split_once('@').unwrap_or((code, "aps1"));
    ensure!(!key.trim().is_empty(), "请输入连接码");
    let (_, host) = RELAYS
        .into_iter()
        .find(|(alias, _)| *alias == name)
        .context("中继简称无效，请使用 use1、usw1、euc1 或 aps1")?;
    let secret = SecretKey::from_bytes(&Sha256::digest(key.as_bytes()).into());
    Ok((secret, format!("https://{host}").parse()?))
}

fn builder(relay: &RelayUrl) -> Builder {
    Endpoint::builder(presets::Minimal).relay_mode(RelayMode::custom([relay.clone()]))
}

async fn ping(client: &reqwest::Client, name: &str, host: &str, log: &Log) {
    let url = format!("https://{}/ping", host.trim_end_matches('.'));
    for round in 1..=3 {
        let started = Instant::now();
        let request = async {
            let response = client.get(&url).send().await?;
            ensure!(response.status().is_success(), "HTTP {}", response.status());
            response.bytes().await?;
            anyhow::Ok(())
        };
        let outcome = match timeout(Duration::from_secs(8), request).await {
            Ok(Ok(())) => "成功".to_owned(),
            Ok(Err(error)) => format!("失败，{error:#}"),
            Err(_) => "超时（上限 8 秒）".to_owned(),
        };
        log(format!(
            "{name} 第 {round} 次，{outcome}，总耗时 {} ms",
            started.elapsed().as_millis()
        ));
    }
}

async fn ping_relays(log: &Log) -> Result<()> {
    let tls = CaTlsConfig::default().client_config(default_provider())?;
    let client = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .pool_max_idle_per_host(0)
        .build()?;
    let [east, west, europe, asia] = RELAYS.map(|(name, host)| ping(&client, name, host, log));
    tokio::join!(east, west, europe, asia);
    Ok(())
}

fn connection_problem(endpoint: &Endpoint, relay: &RelayUrl) -> String {
    let statuses = endpoint.home_relay_status().get();
    if statuses.iter().any(|s| s.is_connected()) {
        return format!("本机已连上中转 {relay}，经中转未能联系到对方，请检查 Mac 是否在线、两端连接码和中继是否一致");
    }
    let mut reason = format!("本机未连上中转 {relay}");
    if let Some(error) = statuses.iter().find_map(|s| s.last_error()) {
        reason.push_str(&format!("，{error:#}"));
    }
    reason
}

async fn online(endpoint: &Endpoint, relay: &RelayUrl, deadline: Instant, log: &Log) -> Result<()> {
    let started = Instant::now();
    log(format!("本机正在连接中转 {relay}"));
    if timeout_at(deadline, endpoint.online()).await.is_err() {
        bail!("{}", connection_problem(endpoint, relay));
    }
    log(format!(
        "本机已连上中转 {relay}，用时 {} ms",
        started.elapsed().as_millis()
    ));
    Ok(())
}

fn log_paths(connection: &Connection, moment: &str, log: &Log) {
    for path in connection.paths().iter() {
        log(format!(
            "  {moment}，{}，已选用={}，往返 {} ms",
            if path.is_ip() { "直连" } else { "中继" },
            path.is_selected(),
            path.rtt().as_millis()
        ));
    }
}

async fn reply(connection: &Connection) -> Result<()> {
    loop {
        let (mut send, mut receive) = match connection.accept_bi().await {
            Ok(streams) => streams,
            Err(ConnectionError::ApplicationClosed(close))
                if close.error_code.into_inner() == 0 =>
            {
                return Ok(())
            }
            Err(error) => return Err(error.into()),
        };
        let data = receive.read_to_end(MAX_MESSAGE).await?;
        ensure!(data.iter().all(|&byte| byte == 7), "收到的数据内容不符");
        send.write_all(&(data.len() as u64).to_le_bytes()).await?;
        send.finish()?;
    }
}

#[allow(dead_code)]
pub async fn serve(code: &str, log: Arc<Log>) -> Result<()> {
    let (secret, relay) = parse_code(code)?;
    let endpoint = builder(&relay)
        .secret_key(secret)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .context("本机无法启动 iroh 端点")?;
    if let Err(error) = online(&endpoint, &relay, Instant::now() + CONNECT_BUDGET, &*log).await {
        log(format!("{error:#}，服务保持运行，等待中转恢复"));
    }
    log("等待客户端，按 Ctrl+C 结束服务".into());
    while let Some(incoming) = endpoint.accept().await {
        let log = log.clone();
        tokio::spawn(async move {
            let connection = match incoming.await {
                Ok(connection) => connection,
                Err(error) => return log(format!("握手失败，{error}")),
            };
            log("客户端已连接".into());
            if let Err(error) = reply(&connection).await {
                log(format!("传输失败，{error:#}"));
            }
            log_paths(&connection, "断开时", &*log);
        });
    }
    bail!("iroh 端点已关闭")
}

async fn connect_peer(
    endpoint: &Endpoint,
    address: &EndpointAddr,
    relay: &RelayUrl,
    deadline: Instant,
    log: &Log,
) -> Result<Connection> {
    online(endpoint, relay, deadline, log).await?;
    let started = Instant::now();
    while Instant::now() < deadline {
        let until = deadline.min(Instant::now() + Duration::from_secs(20));
        let attempt = timeout_at(until, endpoint.connect(address.clone(), ALPN)).await;
        let reason = match attempt {
            Ok(Ok(connection)) => {
                log(format!(
                    "已连接 Mac，用时 {} ms",
                    started.elapsed().as_millis()
                ));
                return Ok(connection);
            }
            Ok(Err(error)) => error.to_string(),
            Err(_) => "握手超时".into(),
        };
        log(format!("{}，{reason}", connection_problem(endpoint, relay)));
        sleep_until(deadline.min(Instant::now() + Duration::from_secs(3))).await;
    }
    bail!("连接时间已用完，{}", connection_problem(endpoint, relay))
}

fn direct(connection: &Connection) -> bool {
    connection
        .paths()
        .iter()
        .any(|path| path.is_selected() && path.is_ip())
}

async fn wait_for_direct(connection: &Connection, log: &Log) -> Result<()> {
    let start = Instant::now();
    for seconds in (0..=20).step_by(2) {
        if seconds != 0 {
            sleep_until(start + Duration::from_secs(seconds)).await;
        }
        if let Some(error) = connection.close_reason() {
            bail!("等待直连时连接断开，{error}");
        }
        if direct(connection) {
            log(format!(
                "已直连，连接后 {} ms 检测到",
                start.elapsed().as_millis()
            ));
            return Ok(());
        }
    }
    log("20 秒内未能直连，走中转".into());
    Ok(())
}

async fn transfer(connection: &Connection, size: usize) -> Result<()> {
    let (mut send, mut receive) = connection.open_bi().await?;
    let data = vec![7u8; size];
    for chunk in data.chunks(256 * 1024) {
        ensure!(
            size <= RELAY_LIMIT || direct(connection),
            "直连中断，停止发送 20 MB"
        );
        send.write_all(chunk).await?;
    }
    send.finish()?;
    let ack = receive.read_to_end(8).await?;
    ensure!(
        ack.as_slice() == (size as u64).to_le_bytes(),
        "Mac 回执与发送长度不符"
    );
    Ok(())
}

async fn measure(connection: &Connection, relay_only: bool, log: &Log) -> Result<()> {
    log_paths(connection, "刚连接", log);
    if !relay_only {
        wait_for_direct(connection, log).await?;
    }
    for (size, rounds) in [(200, 5), (20_000, 3), (RELAY_LIMIT, 3), (MAX_MESSAGE, 1)] {
        if size > RELAY_LIMIT && (relay_only || !direct(connection)) {
            break;
        }
        let rounds = if relay_only { 2 } else { rounds };
        for _ in 0..rounds {
            let started = Instant::now();
            timeout(Duration::from_secs(90), transfer(connection, size))
                .await
                .with_context(|| format!("{size} 字节传输超过 90 秒"))?
                .with_context(|| format!("{size} 字节传输失败"))?;
            let path = if direct(connection) {
                "直连"
            } else {
                "中转"
            };
            log(format!(
                "{size} 字节，{} ms，完成时路径为{path}",
                started.elapsed().as_millis()
            ));
        }
    }
    log_paths(connection, "传输后", log);
    Ok(())
}

pub async fn connect(code: &str, log: &Log) -> Result<()> {
    let (secret, relay) = parse_code(code)?;
    let address = EndpointAddr::new(secret.public()).with_relay_url(relay.clone());
    if let Err(error) = ping_relays(log).await {
        log(format!("无法初始化中继测速，{error:#}，继续连接"));
    }
    let mut remaining = CONNECT_BUDGET;
    let mut failures = Vec::new();
    for relay_only in [false, true] {
        let mode = if relay_only {
            "仅中继"
        } else {
            "自动选择路径"
        };
        log(mode.into());
        let started = Instant::now();
        let deadline = started + remaining;
        let mut config = builder(&relay);
        if relay_only {
            config = config.clear_ip_transports();
        }
        let endpoint = timeout_at(deadline, config.bind())
            .await
            .context("本机启动 iroh 端点超时")?
            .context("本机无法启动 iroh 端点")?;
        let connected = connect_peer(&endpoint, &address, &relay, deadline, log).await;
        remaining = remaining.saturating_sub(started.elapsed());
        let connection = match connected {
            Ok(connection) => connection,
            Err(error) => {
                endpoint.close().await;
                return Err(error.context(mode));
            }
        };
        if let Err(error) = measure(&connection, relay_only, log).await {
            log(format!("{mode}失败，{error:#}"));
            failures.push(mode);
        }
        connection.close(0u32.into(), b"done");
        endpoint.close().await;
    }
    ensure!(failures.is_empty(), "传输失败，{}", failures.join("、"));
    Ok(())
}
