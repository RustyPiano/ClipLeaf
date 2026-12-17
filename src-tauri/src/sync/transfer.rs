use super::frame::{self, HISTORY_FRAME, MAX_FRAME};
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
    let html = r.content_type == ContentType::Text && r.copy.is_some_and(|c| c.value.has_html);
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

pub async fn transmit(link: Link, mut rx: mpsc::Receiver<Message>) {
    while let Some(message) = rx.recv().await {
        if let Err(e) = link.send(&message).await {
            log::warn!("Sync send failed: {e:?}");
            link.close();
            break;
        }
    }
}

fn frames(
    changes: Changes,
    favorites_complete: bool,
) -> impl Iterator<Item = Result<Message, String>> {
    let mut records = changes.records.into_iter().peekable();
    let mut covers = Some(changes.covers);
    std::iter::from_fn(move || {
        let ranges = covers.as_ref()?;
        let mut part = Vec::new();
        let mut size = 128;
        while let Some(record) = records.peek() {
            let bytes = match frame::encode(record, MAX_FRAME) {
                Ok(data) => data.len(),
                Err(e) => return Some(Err(format!("Sync record: {e:?}"))),
            };
            if !part.is_empty() && (size + bytes > HISTORY_FRAME || part.len() == 64) {
                break;
            }
            size += bytes;
            part.push(records.next().unwrap());
        }
        let last = if records.peek().is_some() {
            false
        } else if part.is_empty() {
            true
        } else {
            match frame::encode(ranges, MAX_FRAME) {
                Ok(data) => size + data.len() <= HISTORY_FRAME,
                Err(e) => return Some(Err(format!("Sync intervals: {e:?}"))),
            }
        };
        Some(Ok(Message::Changes {
            records: part,
            covers: if last { covers.take() } else { None },
            favorites_complete: last && favorites_complete,
        }))
    })
}

pub async fn history(
    link: &Link,
    stream: Option<iroh::endpoint::SendStream>,
    after: u64,
    changes: Changes,
    all: bool,
) -> Result<iroh::endpoint::SendStream, String> {
    let mut stream = match stream {
        Some(stream) => stream,
        None => link.open_history().await.map_err(|e| format!("{e:?}"))?,
    };
    for message in frames(changes, all) {
        let message = message?;
        frame::write_history(&mut stream, after, &message)
            .await
            .map_err(|e| format!("Sync history: {e:?}"))?;
        tokio::task::yield_now().await;
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::ranges::Ranges;

    #[test]
    fn history_frames_are_lazy_bounded_and_only_the_last_confirms() {
        let record = Record {
            key: "a".repeat(64),
            alias: None,
            hash: "b".repeat(64),
            content_type: ContentType::Text,
            copy: None,
            label: None,
            pin: None,
            deleted: None,
            content_bytes: 65536,
            inline: Some(Content {
                text: "x".repeat(65536),
                html: None,
            }),
            files: vec![],
        };
        let mut records = vec![record; 12];
        records[6].inline.as_mut().unwrap().text = "\0".repeat(65536);
        let covers = Ranges::up_to(12);
        let changes = Changes {
            records,
            covers: covers.clone(),
        };
        let mut count = 0;
        let mut frames = frames(changes, true).peekable();
        while let Some(message) = frames.next() {
            let message = message.unwrap();
            let len = frame::encode(&(2u64, &message), MAX_FRAME).unwrap().len();
            let Message::Changes {
                records,
                covers: sent,
                favorites_complete,
            } = message
            else {
                panic!()
            };
            assert!(len <= 256 * 1024 || records.len() == 1);
            count += records.len();
            let last = frames.peek().is_none();
            assert_eq!(sent.as_ref(), last.then_some(&covers));
            assert_eq!(favorites_complete, last);
        }
        assert_eq!(count, 12);
    }
}
