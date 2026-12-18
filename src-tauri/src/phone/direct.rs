use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{ensure, Context, Result};
use iroh::endpoint::{RecvStream, SendStream};
use rtc::ice::mdns::MulticastDnsMode;
use rtc::peer_connection::transport::RTCDtlsRole;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::time::{timeout_at, Instant};
use webrtc::data_channel::{DataChannel, DataChannelEvent};
use webrtc::peer_connection::{
    PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCConfigurationBuilder,
    RTCIceCandidateInit, RTCIceServer, RTCPeerConnectionIceEvent, RTCPeerConnectionState,
    RTCSessionDescription, SettingEngineBuilder,
};

use super::{protocol::MAX_SIGNAL, transfer::Pipe, Server};

const STUN: [&str; 2] = ["stun:stun.cloudflare.com:3478", "stun:stun.miwifi.com:3478"];

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Signal {
    Offer {
        id: u32,
        description: Box<RTCSessionDescription>,
    },
    Candidate {
        id: u32,
        candidate: RTCIceCandidateInit,
    },
    Stop {
        id: u32,
    },
    Ping,
    Receipt {
        id: String,
        ok: bool,
    },
}

struct Handler {
    id: u32,
    out: mpsc::Sender<Value>,
    channels: mpsc::Sender<Arc<dyn DataChannel>>,
}

impl Handler {
    fn emit(&self, value: Value) {
        if let Err(error) = self.out.try_send(value) {
            log::debug!("直连信令发送失败：{error}");
        }
    }
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        let local = event.candidate;
        match local.to_json() {
            Ok(mut candidate) => {
                candidate.sdp_mid = None;
                self.emit(json!({"type":"candidate","id":self.id,"candidate":candidate}));
            }
            Err(error) => log::debug!("本机候选转换失败：{error}"),
        }
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        if matches!(
            state,
            RTCPeerConnectionState::Failed | RTCPeerConnectionState::Disconnected
        ) {
            self.emit(json!({"type":"failed","id":self.id}));
        }
    }

    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        if let Err(error) = self.channels.try_send(channel) {
            log::debug!("接收直连通道失败：{error}");
        }
    }
}

fn addresses() -> Vec<SocketAddr> {
    let mut addrs = Vec::new();
    for interface in netdev::get_interfaces() {
        if !interface.is_up() || interface.is_loopback() || interface.is_tun() {
            continue;
        }
        let v4 = interface
            .ipv4_addrs()
            .into_iter()
            .filter(|ip| !ip.is_link_local())
            .map(IpAddr::V4);
        let v6 = interface.global_ipv6_addrs().into_iter().map(IpAddr::V6);
        for ip in v4.chain(v6) {
            if !ip.is_unspecified() && !ip.is_loopback() {
                addrs.push(SocketAddr::new(ip, 0));
            }
        }
    }
    addrs
}

async fn peer(
    id: u32,
    offer: RTCSessionDescription,
    mut incoming: mpsc::Receiver<RTCIceCandidateInit>,
    out: mpsc::Sender<Value>,
    server: Arc<Server>,
    mut replaced: tokio::sync::watch::Receiver<u64>,
) -> Result<()> {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(15);
    let addrs = addresses();
    ensure!(!addrs.is_empty(), "没有可用的 UDP 地址");
    let (channels, mut opened) = mpsc::channel(1);
    let config = RTCConfigurationBuilder::new()
        .with_ice_servers(
            STUN.iter()
                .map(|url| RTCIceServer {
                    urls: vec![url.to_string()],
                    ..Default::default()
                })
                .collect(),
        )
        .build();
    let settings = SettingEngineBuilder::new()
        .with_multicast_dns_mode(MulticastDnsMode::Disabled)
        .with_answering_dtls_role(RTCDtlsRole::Server)
        .build();
    let pc = timeout_at(
        deadline,
        PeerConnectionBuilder::new()
            .with_configuration(config)
            .with_setting_engine(settings)
            .with_handler(Arc::new(Handler {
                id,
                out: out.clone(),
                channels,
            }))
            .with_udp_addrs(addrs)
            .with_data_channel_send_buffer_limit(512 * 1024)
            .build(),
    )
    .await
    .context("建立 WebRTC 超时")??;
    let result = async {
        timeout_at(deadline, async {
            pc.set_remote_description(offer).await?;
            let answer = pc.create_answer(None).await?;
            pc.set_local_description(answer.clone()).await?;
            out.send(json!({"type":"answer","id":id,"description":answer}))
                .await?;
            anyhow::Ok(())
        })
        .await
        .context("交换 SDP 超时")??;
        let candidates = async {
            while let Some(candidate) = incoming.recv().await {
                if let Err(error) = pc.add_ice_candidate(candidate).await {
                    log::debug!("添加手机候选失败：{error}");
                }
            }
            std::future::pending::<Result<()>>().await
        };
        let data = async {
            let channel = timeout_at(deadline, opened.recv())
                .await
                .context("15 秒内未建立直连")?
                .context("直连已关闭")?;
            ensure!(
                matches!(
                    timeout_at(deadline, channel.poll())
                        .await
                        .context("直连通道打开超时")?,
                    Some(DataChannelEvent::OnOpen)
                ),
                "直连通道打开失败"
            );
            let mut pipe = Pipe::Direct(channel);
            loop {
                if let Err(e) = pipe.transfer(&server).await {
                    break Err(e);
                }
            }
        };
        tokio::select! {
            _ = server.until_stopped() => Ok(()),
            _ = replaced.changed() => Ok(()),
            result = candidates => result,
            result = data => result,
        }
    }
    .await;
    pc.close().await?;
    result
}

async fn receive(
    mut recv: RecvStream,
    out: mpsc::Sender<Value>,
    server: Arc<Server>,
) -> Result<()> {
    let mut current = None;
    loop {
        let mut length = [0; 4];
        recv.read_exact(&mut length).await?;
        let length = u32::from_be_bytes(length) as usize;
        ensure!(length <= MAX_SIGNAL, "Invalid signal");
        let mut data = vec![0; length];
        recv.read_exact(&mut data).await?;
        match serde_json::from_slice(&data)? {
            Signal::Ping => out.send(json!({"type":"pong"})).await?,
            Signal::Receipt { id, ok } => server.transfers.complete(
                &id,
                if ok {
                    Ok(())
                } else {
                    Err(anyhow::anyhow!("Phone transfer failed"))
                },
            ),
            Signal::Offer { id, description } => {
                let (tx, rx) = mpsc::channel(128);
                server.direct.send_modify(|n| *n += 1);
                let replaced = server.direct.subscribe();
                current = Some((id, tx));
                let out = out.clone();
                let server = server.clone();
                tokio::spawn(async move {
                    if let Err(error) =
                        peer(id, *description, rx, out.clone(), server, replaced).await
                    {
                        log::debug!("Phone WebRTC: {error}");
                        if out.send(json!({"type":"failed","id":id})).await.is_err() {
                            log::debug!("Phone signal closed");
                        }
                    }
                });
            }
            Signal::Candidate { id, candidate } => {
                if let Some((active, tx)) = &current {
                    let host = candidate.candidate.split_whitespace().nth(4);
                    if *active == id
                        && host.is_some_and(|s| s.parse::<IpAddr>().is_ok())
                        && tx.try_send(candidate).is_err()
                    {
                        out.send(json!({"type":"failed","id":id})).await?;
                    }
                }
            }
            Signal::Stop { id } => {
                if current.as_ref().is_some_and(|(active, _)| *active == id) {
                    server.direct.send_modify(|n| *n += 1);
                    current = None;
                }
            }
        }
    }
}

pub(super) async fn signal(
    mut send: SendStream,
    recv: RecvStream,
    server: Arc<Server>,
) -> Result<()> {
    send.set_priority(2)?;
    let (out, mut rx) = mpsc::channel(256);
    let mut offers = server.transfers.pending.subscribe();
    offers.mark_changed();
    out.send(json!({"type":"hello","stun":STUN})).await?;
    let writer = async {
        loop {
            let message = tokio::select! {
                Some(value) = rx.recv() => value,
                result = offers.changed() => {
                    result?;
                    json!({"type":"offers","items":&*offers.borrow_and_update()})
                }
            };
            let data = serde_json::to_vec(&message)?;
            ensure!(data.len() <= MAX_SIGNAL, "Signal too large");
            send.write_all(&(data.len() as u32).to_be_bytes()).await?;
            send.write_all(&data).await?;
        }
    };
    tokio::select! {
        result = receive(recv, out, server) => result,
        result = writer => result,
    }
}
