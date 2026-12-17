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
    RTCIceCandidateInit, RTCIceCandidateType, RTCIceServer, RTCPeerConnectionIceErrorEvent,
    RTCPeerConnectionIceEvent, RTCPeerConnectionState, RTCSessionDescription, SettingEngineBuilder,
};

use crate::{protocol::MAX_SIGNAL, transfer::Pipe, Options};

const STUN: [&str; 2] = ["stun:stun.cloudflare.com:3478", "stun:stun.miwifi.com:3478"];

pub struct StunLog;

impl log::Log for StunLog {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target().ends_with("::stun_gatherer")
            || metadata.target() == "webrtc::peer_connection::driver"
    }

    fn log(&self, record: &log::Record<'_>) {
        if record.target().ends_with("::stun_gatherer") {
            eprintln!("STUN 异常：{}", record.args());
        } else if self.enabled(record.metadata()) && record.args().to_string().contains("bind UDP")
        {
            eprintln!("UDP 绑定失败：{}", record.args());
        }
    }

    fn flush(&self) {}
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Signal {
    Offer {
        id: u32,
        description: RTCSessionDescription,
    },
    Candidate {
        id: u32,
        candidate: RTCIceCandidateInit,
    },
    Stop {
        id: u32,
    },
    Event {
        seq: u32,
        time: String,
        message: String,
    },
    Ping {
        seq: u32,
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
            eprintln!("直连信令发送失败：{error}");
        }
    }
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Handler {
    async fn on_ice_candidate(&self, event: RTCPeerConnectionIceEvent) {
        let local = event.candidate;
        if local.typ == RTCIceCandidateType::Host {
            println!("绑定 UDP {} 端口 {}", local.address, local.port);
        } else {
            println!(
                "本机候选 {} {} 端口 {}",
                local.typ, local.address, local.port
            );
        }
        match local.to_json() {
            Ok(mut candidate) => {
                candidate.sdp_mid = None;
                self.emit(json!({"type":"candidate","id":self.id,"candidate":candidate}));
            }
            Err(error) => eprintln!("本机候选转换失败：{error}"),
        }
    }

    async fn on_ice_candidate_error(&self, event: RTCPeerConnectionIceErrorEvent) {
        eprintln!(
            "STUN 失败 {} {} {}",
            event.url, event.error_code, event.error_text
        );
    }

    async fn on_connection_state_change(&self, state: RTCPeerConnectionState) {
        println!("电脑 WebRTC {state}");
        if matches!(
            state,
            RTCPeerConnectionState::Failed | RTCPeerConnectionState::Disconnected
        ) {
            self.emit(
                json!({"type":"failed","id":self.id,"reason":format!("电脑 WebRTC {state}")}),
            );
        }
    }

    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        if let Err(error) = self.channels.try_send(channel) {
            eprintln!("接收直连通道失败：{error}");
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

async fn log_pair(pc: &impl PeerConnection, start: Instant) -> Result<()> {
    let sctp = pc.sctp().await.context("缺少 SCTP 通道")?;
    let pair = sctp
        .transport()
        .ice_transport()
        .get_selected_candidate_pair()
        .await?
        .context("未找到选中的 ICE 线路")?;
    let local = pair.local();
    let remote = pair.remote();
    let ip: IpAddr = remote.address.parse()?;
    let lan = netdev::get_interfaces()
        .iter()
        .flat_map(|interface| interface.ip_addrs_with_prefix())
        .any(|net| net.addr().to_string() == local.address && net.contains(&ip));
    println!(
        "直连成功 {} ms 电脑 {} {} 手机 {} {} {} 局域网={}",
        start.elapsed().as_millis(),
        local.typ,
        SocketAddr::new(local.address.parse()?, local.port),
        remote.typ,
        SocketAddr::new(ip, remote.port),
        if ip.is_ipv4() { "IPv4" } else { "IPv6" },
        if lan { "是" } else { "否" }
    );
    Ok(())
}

async fn peer(
    id: u32,
    offer: RTCSessionDescription,
    mut incoming: mpsc::Receiver<RTCIceCandidateInit>,
    out: mpsc::Sender<Value>,
    options: Arc<Options>,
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
                    eprintln!("添加手机候选失败：{error}");
                }
            }
            anyhow::Ok(())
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
            if let Err(error) = log_pair(&pc, start).await {
                eprintln!("读取直连线路失败：{error}");
            }
            let mut pipe = Pipe::Direct(channel);
            loop {
                if let Err(error) = pipe.transfer(options.file.as_ref()).await {
                    break Err(error);
                }
            }
        };
        tokio::select! {
            result = candidates => result,
            result = data => result,
        }
    }
    .await;
    if let Err(error) = pc.close().await {
        eprintln!("关闭直连失败：{error}");
    }
    result
}

async fn receive(
    mut recv: RecvStream,
    out: mpsc::Sender<Value>,
    options: Arc<Options>,
) -> Result<()> {
    let mut current = None;
    let mut ignored = 0;
    let mut received = 0;
    loop {
        let mut length = [0; 4];
        recv.read_exact(&mut length).await?;
        let length = u32::from_be_bytes(length) as usize;
        ensure!(length <= MAX_SIGNAL, "信令过长");
        let mut data = vec![0; length];
        recv.read_exact(&mut data).await?;
        match serde_json::from_slice(&data)? {
            Signal::Event { seq, time, message } => {
                println!("网页 {time} {message}");
                out.send(json!({"type":"ack","seq":seq})).await?;
            }
            Signal::Ping { seq } => out.send(json!({"type":"pong","seq":seq})).await?,
            Signal::Offer { id, description } => {
                ensure!(options.direct, "电脑已禁用直连");
                let (tx, rx) = mpsc::channel(128);
                current = Some((id, tx));
                ignored = 0;
                received = 0;
                println!("开始直连 {id}");
                let out = out.clone();
                let options = options.clone();
                tokio::spawn(async move {
                    if let Err(error) = peer(id, description, rx, out.clone(), options).await {
                        eprintln!("直连失败，使用中转：{error:#}");
                        if let Err(err) = out
                            .send(json!({"type":"failed","id":id,"reason":format!("{error:#}")}))
                            .await
                        {
                            eprintln!("发送直连结果失败：{err}");
                        }
                    }
                });
            }
            Signal::Candidate { id, candidate } => {
                if let Some((active, tx)) = &current {
                    if *active != id {
                        continue;
                    }
                    let fields: Vec<_> = candidate.candidate.split_whitespace().collect();
                    if fields.get(4).is_some_and(|host| {
                        host.trim_end_matches('.')
                            .to_ascii_lowercase()
                            .ends_with(".local")
                    }) {
                        ignored += 1;
                        println!("忽略 .local 候选 {ignored} 个");
                        continue;
                    }
                    if fields.len() < 8 {
                        eprintln!("手机候选不完整");
                        continue;
                    }
                    received += 1;
                    println!(
                        "手机候选 {} {} {}:{}",
                        fields[7], fields[2], fields[4], fields[5]
                    );
                    if let Err(error) = tx.try_send(candidate) {
                        eprintln!("转交手机候选失败：{error}");
                    }
                }
            }
            Signal::Stop { id } => {
                if current.as_ref().is_some_and(|(active, _)| *active == id) {
                    println!("结束直连 {id}，收到 {received} 个候选，忽略 {ignored} 个 .local");
                    current = None;
                }
            }
        }
    }
}

pub async fn signal(mut send: SendStream, recv: RecvStream, options: Arc<Options>) -> Result<()> {
    let (out, mut rx) = mpsc::channel(256);
    let file = options.file.as_ref().map(|file| &file.header);
    out.send(json!({"type":"hello","file":file,"direct":options.direct,"stun":STUN}))
        .await?;
    let writer = async {
        while let Some(message) = rx.recv().await {
            let data = serde_json::to_vec(&message)?;
            ensure!(data.len() <= MAX_SIGNAL, "信令过长");
            send.write_all(&(data.len() as u32).to_be_bytes()).await?;
            send.write_all(&data).await?;
        }
        Err::<(), _>(anyhow::anyhow!("信令发送结束"))
    };
    tokio::try_join!(receive(recv, out, options), writer)?;
    Ok(())
}
