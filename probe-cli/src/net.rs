use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};
use iroh::endpoint::{presets, Connection, ConnectionError};
use iroh::{Endpoint, SecretKey};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use tokio::time::{sleep, timeout};

const ALPN: &[u8] = b"clipleaf/probe/0";
const MAX_MESSAGE: usize = 64 * 1024 * 1024;

pub type Log = dyn Fn(String) + Send + Sync;

fn secret(key: &str) -> SecretKey {
    SecretKey::from_bytes(&Sha256::digest(key.as_bytes()).into())
}

async fn bring_online(endpoint: &Endpoint, log: &Log) -> Result<()> {
    let started = Instant::now();
    timeout(Duration::from_secs(60), endpoint.online())
        .await
        .context("60 秒内未连上中继")?;
    log(format!(
        "上线用时 {} ms，中继 {:?}",
        started.elapsed().as_millis(),
        endpoint
            .addr()
            .relay_urls()
            .map(|url| url.to_string())
            .collect::<Vec<_>>()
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
pub async fn serve(key: &str, clients: u32, log: Arc<Log>) -> Result<()> {
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(secret(key))
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    bring_online(&endpoint, &*log).await?;
    let finished = Arc::new(Semaphore::new(0));
    let accept = async {
        while let Some(incoming) = endpoint.accept().await {
            let finished = finished.clone();
            let log = log.clone();
            tokio::spawn(async move {
                let connection = match incoming.await {
                    Ok(connection) => connection,
                    Err(error) => return log(format!("握手失败，{error}")),
                };
                log("客户端已连接".into());
                if let Err(error) = reply(&connection).await {
                    log(format!("传输失败，{error:#}"));
                    return;
                }
                log_paths(&connection, "断开时", &*log);
                finished.add_permits(1);
            });
        }
    };
    let completed = tokio::select! {
        _ = accept => false,
        result = finished.acquire_many(clients) => result.is_ok(),
        _ = sleep(Duration::from_secs(900)) => false,
    };
    endpoint.close().await;
    ensure!(completed, "服务提前结束或 15 分钟内未完成 {clients} 次连接");
    log(format!("{clients} 次连接已结束"));
    Ok(())
}

pub async fn connect(key: &str, log: &Log) -> Result<()> {
    ensure!(!key.is_empty(), "请输入连接码");
    let mut failures = 0;
    for relay_only in [false, true] {
        log(if relay_only {
            "仅中继"
        } else {
            "自动选择路径"
        }
        .to_owned());
        let builder = Endpoint::builder(presets::N0);
        let endpoint = if relay_only {
            builder.clear_ip_transports()
        } else {
            builder
        }
        .bind()
        .await?;
        bring_online(&endpoint, log).await?;
        let deadline = Instant::now() + Duration::from_secs(600);
        let connection = loop {
            let started = Instant::now();
            let attempt = timeout(
                Duration::from_secs(20),
                endpoint.connect(secret(key).public(), ALPN),
            )
            .await;
            match attempt {
                Ok(Ok(connection)) => {
                    log(format!("连接用时 {} ms", started.elapsed().as_millis()));
                    break connection;
                }
                Ok(Err(error)) => log(format!("连接失败，{error}")),
                Err(_) => log("连接超时".into()),
            }
            if Instant::now() >= deadline {
                endpoint.close().await;
                anyhow::bail!("无法连接 Mac");
            }
            sleep(Duration::from_secs(5)).await;
        };
        log_paths(&connection, "刚连接", log);
        sleep(Duration::from_secs(3)).await;
        log_paths(&connection, "3 秒后", log);
        for (size, rounds) in [(200, 5), (20_000, 3), (2_000_000, 3), (20_000_000, 1)] {
            for _ in 0..rounds {
                let started = Instant::now();
                let transfer = async {
                    let (mut send, mut receive) = connection.open_bi().await?;
                    send.write_all(&vec![7u8; size]).await?;
                    send.finish()?;
                    let ack = receive.read_to_end(8).await?;
                    ensure!(
                        ack.as_slice() == (size as u64).to_le_bytes(),
                        "Mac 回执与发送长度不符"
                    );
                    anyhow::Ok(())
                };
                match timeout(Duration::from_secs(240), transfer).await {
                    Ok(Ok(())) => log(format!(
                        "  {size} 字节，{} ms",
                        started.elapsed().as_millis()
                    )),
                    Ok(Err(error)) => {
                        failures += 1;
                        log(format!("{size} 字节传输失败，{error:#}"));
                    }
                    Err(_) => {
                        failures += 1;
                        log(format!("{size} 字节传输超过 240 秒"));
                    }
                }
            }
        }
        log_paths(&connection, "传输后", log);
        connection.close(0u32.into(), b"done");
        endpoint.close().await;
    }
    ensure!(failures == 0, "共 {failures} 轮传输失败");
    Ok(())
}
