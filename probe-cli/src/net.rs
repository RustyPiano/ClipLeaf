use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use iroh::endpoint::{presets, Connection};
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
        .context("no relay connection after 60 s")?;
    log(format!(
        "online in {} ms, relay {:?}",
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
            "  {moment}: {} selected={} rtt={} ms",
            if path.is_ip() { "direct" } else { "relay" },
            path.is_selected(),
            path.rtt().as_millis()
        ));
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
                let Ok(connection) = incoming.await else {
                    return;
                };
                log("client connected".into());
                while let Ok((mut send, mut receive)) = connection.accept_bi().await {
                    let Ok(data) = receive.read_to_end(MAX_MESSAGE).await else {
                        break;
                    };
                    if send
                        .write_all(&(data.len() as u64).to_le_bytes())
                        .await
                        .is_err()
                    {
                        break;
                    }
                    let _ = send.finish();
                }
                log_paths(&connection, "at close", &*log);
                finished.add_permits(1);
            });
        }
    };
    tokio::select! {
        _ = accept => {}
        _ = finished.acquire_many(clients) => log(format!("all {clients} clients finished")),
        _ = sleep(Duration::from_secs(900)) => log("stopped after 15 minutes".into()),
    }
    endpoint.close().await;
    Ok(())
}

pub async fn connect(key: &str, log: &Log) -> Result<()> {
    for relay_only in [false, true] {
        log(format!("relay_only={relay_only}"));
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
                    log(format!("connected in {} ms", started.elapsed().as_millis()));
                    break connection;
                }
                _ if Instant::now() > deadline => {
                    anyhow::bail!("the server never became reachable")
                }
                _ => sleep(Duration::from_secs(5)).await,
            }
        };
        log_paths(&connection, "at connect", log);
        sleep(Duration::from_secs(3)).await;
        log_paths(&connection, "after 3 s", log);
        for (size, rounds) in [(200, 5), (20_000, 3), (2_000_000, 3), (20_000_000, 1)] {
            for _ in 0..rounds {
                let started = Instant::now();
                let transfer = async {
                    let (mut send, mut receive) = connection.open_bi().await?;
                    send.write_all(&vec![7u8; size]).await?;
                    send.finish()?;
                    receive.read_to_end(8).await?;
                    anyhow::Ok(())
                };
                match timeout(Duration::from_secs(240), transfer).await {
                    Ok(Ok(())) => log(format!(
                        "  {size} bytes: {} ms",
                        started.elapsed().as_millis()
                    )),
                    Ok(Err(error)) => log(format!("  {size} bytes failed: {error}")),
                    Err(_) => log(format!("  {size} bytes: more than 240 s")),
                }
            }
        }
        log_paths(&connection, "at end", log);
        connection.close(0u32.into(), b"done");
        endpoint.close().await;
    }
    Ok(())
}
