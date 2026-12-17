use iroh::endpoint::{RecvStream, SendStream};
use serde::{de::DeserializeOwned, Serialize};

use super::wire::{Message, Record, INLINE_BYTES, PROTOCOL};

pub const MAX_FRAME: usize = 16 * 1024 * 1024;
pub const SMALL_FRAME: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Invalid,
    TooLarge,
    Interrupted,
}

pub fn encode(value: &impl Serialize, max: usize) -> Result<Vec<u8>, Error> {
    let mut buf = vec![0; 4];
    serde_json::to_writer(&mut buf, value).map_err(|_| Error::Invalid)?;
    let len = buf.len() - 4;
    if len > max {
        return Err(Error::TooLarge);
    }
    buf[..4].copy_from_slice(&(len as u32).to_be_bytes());
    Ok(buf)
}

pub async fn write(send: &mut SendStream, data: &impl Serialize) -> Result<(), Error> {
    send.write_all(&encode(data, SMALL_FRAME)?)
        .await
        .map_err(|_| Error::Interrupted)
}

pub async fn read<T: DeserializeOwned>(recv: &mut RecvStream, max: usize) -> Result<T, Error> {
    let mut len = [0; 4];
    recv.read_exact(&mut len)
        .await
        .map_err(|_| Error::Interrupted)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(Error::TooLarge);
    }
    let mut buf = vec![0; len];
    recv.read_exact(&mut buf)
        .await
        .map_err(|_| Error::Interrupted)?;
    serde_json::from_slice(&buf).map_err(|_| Error::Invalid)
}

fn valid_record(record: &Record) -> bool {
    record.inline.as_ref().is_none_or(|content| {
        content.text.len() + content.html.as_ref().map_or(0, String::len) <= INLINE_BYTES
    })
}

pub fn validate(message: &Message) -> Result<(), Error> {
    let valid = match message {
        Message::Hello { protocol, .. } => *protocol == PROTOCOL,
        Message::Changes {
            records, covers, ..
        } => {
            records.iter().all(valid_record)
                && covers
                    .as_ref()
                    .is_none_or(|r| r.is_valid() && r.last() < i64::MAX)
        }
        Message::Copied { record } => valid_record(record),
        Message::Have { have, .. } => have.values().all(|r| r.is_valid() && r.last() < i64::MAX),
        _ => true,
    };
    valid.then_some(()).ok_or(Error::Invalid)
}
