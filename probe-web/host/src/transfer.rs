use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};
use bytes::BytesMut;
use iroh::endpoint::{RecvStream, SendStream};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use webrtc::data_channel::{DataChannel, DataChannelEvent};

use crate::protocol::{Header, MAX_CHUNK, MAX_HEADER};

pub struct SharedFile {
    path: PathBuf,
    pub header: Header,
}

impl SharedFile {
    pub fn new(path: PathBuf) -> Result<Self> {
        let info = path.metadata()?;
        ensure!(info.is_file(), "请选择普通文件");
        let name = path
            .file_name()
            .context("缺少文件名")?
            .to_string_lossy()
            .into_owned();
        let header = Header {
            name,
            size: info.len(),
            mime: "application/octet-stream".into(),
        };
        Ok(Self { path, header })
    }
}

pub enum Pipe {
    Relay(SendStream, RecvStream),
    Direct(Arc<dyn DataChannel>),
}

impl Pipe {
    async fn read(&mut self, data: &mut [u8]) -> Result<()> {
        match self {
            Self::Relay(_, recv) => recv.read_exact(data).await?,
            Self::Direct(channel) => loop {
                match channel.poll().await {
                    Some(DataChannelEvent::OnMessage(msg)) => {
                        ensure!(
                            !msg.is_string && msg.data.len() == data.len(),
                            "数据块长度或类型错误"
                        );
                        data.copy_from_slice(&msg.data);
                        break;
                    }
                    Some(
                        DataChannelEvent::OnBufferedAmountLow
                        | DataChannelEvent::OnBufferedAmountHigh,
                    ) => continue,
                    _ => bail!("直连通道中断"),
                }
            },
        }
        Ok(())
    }

    async fn write(&mut self, data: &[u8]) -> Result<()> {
        match self {
            Self::Relay(send, _) => send.write_all(data).await?,
            Self::Direct(channel) => channel.send(BytesMut::from(data)).await?,
        }
        Ok(())
    }

    async fn length(&mut self, max: usize) -> Result<usize> {
        let mut bytes = [0; 4];
        self.read(&mut bytes).await?;
        let size = u32::from_be_bytes(bytes) as usize;
        ensure!((1..=max).contains(&size), "长度超出范围 {size}");
        Ok(size)
    }

    pub async fn transfer(&mut self, shared: Option<&SharedFile>) -> Result<()> {
        let mut op = [0];
        self.read(&mut op).await?;
        if op[0] == 3 {
            return self.write(&op).await;
        }
        let start = Instant::now();
        let chunk = self.length(MAX_CHUNK).await?;
        let (header, mut file) = match op[0] {
            1 => {
                let mut data = vec![0; self.length(MAX_HEADER).await?];
                self.read(&mut data).await?;
                (serde_json::from_slice::<Header>(&data)?, None)
            }
            2 => {
                let shared = shared.context("未指定下载文件")?;
                let file = File::open(&shared.path).await?;
                ensure!(
                    file.metadata().await?.len() == shared.header.size,
                    "文件大小已变化"
                );
                let data = serde_json::to_vec(&shared.header)?;
                ensure!(data.len() <= MAX_HEADER, "文件名过长");
                self.write(&(data.len() as u32).to_be_bytes()).await?;
                self.write(&data).await?;
                (shared.header.clone(), Some(file))
            }
            _ => bail!("未知传输请求"),
        };
        let mut remaining = header.size;
        let mut buf = vec![0; chunk];
        let mut hash = Sha256::new();
        while remaining > 0 {
            let part = &mut buf[..remaining.min(chunk as u64) as usize];
            if let Some(file) = &mut file {
                file.read_exact(part).await?;
                self.write(part).await?;
            } else {
                self.read(part).await?;
            }
            hash.update(&*part);
            remaining -= part.len() as u64;
        }
        let digest = hex::encode(hash.finalize());
        self.write(digest.as_bytes()).await?;
        let mut receipt = [0; 64];
        self.read(&mut receipt).await?;
        ensure!(
            receipt.as_slice() == digest.as_bytes(),
            "手机文件摘要不一致"
        );
        self.write(&[1]).await?;
        let elapsed = start.elapsed();
        let path = match self {
            Self::Relay(send, _) => {
                send.finish()?;
                "relay"
            }
            Self::Direct(_) => "direct",
        };
        println!(
            "{}",
            json!({
                "name":header.name, "mime":header.mime, "size":header.size, "sha256":digest,
                "direction":if file.is_some() {"download"} else {"upload"},
                "path":path, "ms":elapsed.as_millis(),
                "bytesPerSecond":(header.size as f64 / elapsed.as_secs_f64()) as u64
            })
        );
        Ok(())
    }
}
