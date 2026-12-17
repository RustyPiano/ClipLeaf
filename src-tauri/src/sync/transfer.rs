use super::frame::{self, MAX_FRAME};
use super::net::{Error, Link, Peer, Writer};
use super::wire::{Content, FetchRequest, Message, Record};
use crate::storage::{
    sync::{Changes, Payload},
    ContentType,
};
use tokio::sync::{mpsc, oneshot};

pub enum Response {
    Content(Payload),
    Files(Option<super::files::Source>),
}

pub struct Request {
    pub peer: Peer,
    pub request: FetchRequest,
    pub reply: oneshot::Sender<Result<Response, Error>>,
}

pub async fn serve(
    tx: mpsc::UnboundedSender<Request>,
    peer: Peer,
    request: FetchRequest,
    mut writer: Writer,
) -> Result<(), Error> {
    let (reply, rx) = oneshot::channel();
    tx.send(Request {
        peer,
        request: request.clone(),
        reply,
    })
    .map_err(|_| Error::Cancelled)?;
    let payload = match rx.await.map_err(|_| Error::Cancelled)?? {
        Response::Content(payload) => payload,
        Response::Files(source) => return super::files::serve(source, request, writer).await,
    };
    match payload {
        Payload::Text(body) => {
            writer.write_all(body.text.as_bytes()).await?;
            if let Some(html) = body.html {
                writer.write_all(html.as_bytes()).await?;
            }
        }
        Payload::Image(bytes) => writer.write_all(&bytes).await?,
    }
    writer.finish()
}

pub async fn fetch(link: Link, r: Record) -> Result<Payload, String> {
    let mut stream = link
        .fetch(&FetchRequest::Content {
            key: r.key,
            hash: r.hash,
        })
        .await
        .map_err(|e| format!("{e:?}"))?;
    let html = r.copy.is_some_and(|c| c.value.has_html);
    let size = usize::try_from(r.content_bytes).map_err(|e| e.to_string())?;
    let limit = size.saturating_add(if html { 50_000_000 } else { 0 });
    let mut buf = vec![0; 65536];
    let mut bytes = Vec::new();
    while let Some(n) = stream.read(&mut buf).await.map_err(|e| format!("{e:?}"))? {
        if bytes.len().saturating_add(n) > limit {
            return Err("Oversized content".into());
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    if bytes.len() < size {
        return Err("Incomplete content".into());
    }
    match r.content_type {
        ContentType::Text => {
            let html = if html {
                Some(String::from_utf8(bytes.split_off(size)).map_err(|e| e.to_string())?)
            } else {
                None
            };
            Ok(Payload::Text(Content {
                text: String::from_utf8(bytes).map_err(|e| e.to_string())?,
                html,
            }))
        }
        ContentType::Image => Ok(Payload::Image(bytes)),
        ContentType::Files => Err("Unexpected file payload".into()),
    }
}

pub async fn transmit(link: Link, mut rx: mpsc::UnboundedReceiver<Message>) {
    while let Some(message) = rx.recv().await {
        if let Err(e) = link.send(&message).await {
            log::warn!("Sync send failed: {e:?}");
            link.close();
            break;
        }
    }
}

pub fn frames(changes: Changes, favorites_complete: bool) -> Result<Vec<Message>, String> {
    let mut result = vec![];
    let mut part = vec![];
    let mut size = 0;
    for record in changes.records {
        let bytes = frame::encode(&record, MAX_FRAME)
            .map_err(|e| format!("{e:?}"))?
            .len();
        if bytes + 128 > MAX_FRAME {
            return Err("Sync record exceeds frame size".into());
        }
        if size + bytes + 128 > MAX_FRAME || part.len() == 64 {
            result.push(Message::Changes {
                records: std::mem::take(&mut part),
                covers: None,
                favorites_complete: false,
            });
            size = 0;
        }
        part.push(record);
        size += bytes;
    }
    let cover_size = frame::encode(&changes.covers, MAX_FRAME)
        .map_err(|e| format!("{e:?}"))?
        .len();
    if size + cover_size + 128 > MAX_FRAME && !part.is_empty() {
        result.push(Message::Changes {
            records: std::mem::take(&mut part),
            covers: None,
            favorites_complete: false,
        });
    }
    result.push(Message::Changes {
        records: part,
        covers: Some(changes.covers),
        favorites_complete,
    });
    Ok(result)
}
