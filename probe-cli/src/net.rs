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

fn secret(key: &str) -> SecretKey {
    SecretKey::from_bytes(&Sha256::digest(key.as_bytes()).into())
}

async fn bring_online(endpoint: &Endpoint) -> Result<()> {
    let started = Instant::now();
    timeout(Duration::from_secs(60), endpoint.online())
        .await
        .context("no relay connection after 60 s")?;
    println!(
        "online in {} ms, relay {:?}",
        started.elapsed().as_millis(),
        endpoint.addr().relay_urls().map(|url| url.to_string()).collect::<Vec<_>>()
    );
    Ok(())
}

fn print_paths(connection: &Connection, moment: &str) {
    for path in connection.paths().iter() {
        println!(
            "  {moment}: {} selected={} rtt={} ms",
            if path.is_ip() { "direct" } else { "relay" },
            path.is_selected(),
            path.rtt().as_millis()
        );
    }
}

pub async fn serve(key: &str, clients: u32) -> Result<()> {
    let endpoint = Endpoint::builder(presets::N0)
        .secret_key(secret(key))
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    bring_online(&endpoint).await?;
    let finished = Arc::new(Semaphore::new(0));
    let accept = async {
        while let Some(incoming) = endpoint.accept().await {
            let finished = finished.clone();
            tokio::spawn(async move {
                let Ok(connection) = incoming.await else { return };
                println!("client connected");
                while let Ok((mut send, mut receive)) = connection.accept_bi().await {
                    let Ok(data) = receive.read_to_end(MAX_MESSAGE).await else { break };
                    if send.write_all(&(data.len() as u64).to_le_bytes()).await.is_err() {
                        break;
                    }
                    let _ = send.finish();
                }
                print_paths(&connection, "at close");
                finished.add_permits(1);
            });
        }
    };
    tokio::select! {
        _ = accept => {}
        _ = finished.acquire_many(clients) => println!("all {clients} clients finished"),
        _ = sleep(Duration::from_secs(900)) => println!("stopped after 15 minutes"),
    }
    endpoint.close().await;
    Ok(())
}

pub async fn connect(key: &str) -> Result<()> {
    for relay_only in [false, true] {
        println!("relay_only={relay_only}");
        let builder = Endpoint::builder(presets::N0);
        let endpoint = if relay_only { builder.clear_ip_transports() } else { builder }
            .bind()
            .await?;
        bring_online(&endpoint).await?;
        let deadline = Instant::now() + Duration::from_secs(780);
        let connection = loop {
            let started = Instant::now();
            let attempt = timeout(
                Duration::from_secs(20),
                endpoint.connect(secret(key).public(), ALPN),
            )
            .await;
            match attempt {
                Ok(Ok(connection)) => {
                    println!("connected in {} ms", started.elapsed().as_millis());
                    break connection;
                }
                _ if Instant::now() > deadline => anyhow::bail!("the server never became reachable"),
                _ => sleep(Duration::from_secs(5)).await,
            }
        };
        print_paths(&connection, "at connect");
        sleep(Duration::from_secs(3)).await;
        print_paths(&connection, "after 3 s");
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
                    Ok(Ok(())) => println!("  {size} bytes: {} ms", started.elapsed().as_millis()),
                    Ok(Err(error)) => println!("  {size} bytes failed: {error}"),
                    Err(_) => println!("  {size} bytes: more than 240 s"),
                }
            }
        }
        print_paths(&connection, "at end");
        connection.close(0u32.into(), b"done");
        endpoint.close().await;
    }
    Ok(())
}
