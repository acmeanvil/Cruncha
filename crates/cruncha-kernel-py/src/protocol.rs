// SPDX-License-Identifier: GPL-3.0-or-later
//! Framing, the same as `python/cruncha_worker/protocol.py`: a 4-byte big-endian length and a
//! UTF-8 JSON header; a header with `"blobs": n` is followed by `n` raw byte frames.
//!
//! What the app reads from the worker is held to [`Caps`] for the kind of answer it expects
//! (ADR-0032 SBX-6): a frame announced larger than its cap is refused before anything is read,
//! and once a message has begun, the rest of it must arrive within a deadline, so a worker that
//! announces a frame and stops can't hold the app's read open.

use serde_json::Value as Json;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Frames are capped well below 4 GiB (what the worker writes; it reads under the same cap).
pub const MAX_FRAME: u32 = 1 << 31;

/// The most one answer may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    /// The JSON header, in bytes.
    pub header: u32,
    /// One blob, in bytes.
    pub blob: u32,
    /// How many blobs.
    pub blobs: u64,
    /// Header and blobs together, in bytes.
    pub total: u64,
}

impl Caps {
    /// A run's answer (values as JSON in the header; images and specs as blobs). The header
    /// holds every value the cell defined: a million-element array is about 25 MB of JSON.
    pub const RUN: Caps = Caps { header: 256 << 20, blob: 32 << 20, blobs: 256, total: 512 << 20 };
    /// Every other answer (hello, scan, rename, drop, reset): a source and some names.
    pub const SMALL: Caps = Caps { header: 16 << 20, blob: 1 << 20, blobs: 4, total: 16 << 20 };
    /// What the worker reads from the app: its own cap.
    pub const ANY: Caps = Caps { header: MAX_FRAME - 1, blob: MAX_FRAME - 1, blobs: u64::MAX, total: u64::MAX };
}

/// Once a message's first bytes have arrived, the rest must follow within this. A message is
/// written whole by the worker, so even 512 MB takes a second or two over a pipe.
pub const MESSAGE_DEADLINE: Duration = Duration::from_secs(30);

/// Why a message wasn't read.
#[derive(Debug)]
pub enum ReadError {
    /// The channel failed or closed.
    Io(std::io::Error),
    /// A frame or the message was over its cap: `what` and the limit.
    TooLarge(String),
    /// The message began but its rest didn't arrive within the deadline.
    Stalled(Duration),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Io(e) => write!(f, "{e}"),
            ReadError::TooLarge(what) => write!(f, "{what}"),
            ReadError::Stalled(d) => write!(f, "the worker stopped sending in the middle of an answer (nothing more within {} s)", d.as_secs()),
        }
    }
}

impl From<std::io::Error> for ReadError {
    fn from(e: std::io::Error) -> ReadError {
        ReadError::Io(e)
    }
}

async fn read_frame<R: AsyncRead + Unpin>(r: &mut R, n: u32) -> std::io::Result<Vec<u8>> {
    // Read as the bytes arrive rather than allocating what the header announces (ADR-0038).
    let mut buf = Vec::with_capacity((n as usize).min(1 << 20));
    let got = (&mut *r).take(u64::from(n)).read_to_end(&mut buf).await?;
    if got != n as usize {
        return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, format!("frame cut short: {got} of {n} bytes")));
    }
    Ok(buf)
}

fn mb(n: u64) -> String {
    crate::limits::bytes(n)
}

/// One message, under `caps`: the first length waits as long as the caller does; the rest
/// must arrive within `deadline`.
pub async fn read_message_within<R: AsyncRead + Unpin>(r: &mut R, caps: Caps, deadline: Duration) -> Result<(Json, Vec<Vec<u8>>), ReadError> {
    let n = r.read_u32().await?;
    if n >= MAX_FRAME || n > caps.header {
        return Err(ReadError::TooLarge(format!("the worker's answer is larger than the {} it may send", mb(caps.header as u64))));
    }
    let rest = async {
        let header: Json = serde_json::from_slice(&read_frame(r, n).await?).map_err(std::io::Error::other)?;
        let count = header.get("blobs").and_then(Json::as_u64).unwrap_or(0);
        if count > caps.blobs {
            return Err(ReadError::TooLarge(format!("the worker's answer has {count} parts, more than the {} it may send", caps.blobs)));
        }
        let mut total = u64::from(n);
        let mut blobs = Vec::with_capacity(count.min(64) as usize);
        for _ in 0..count {
            let b = r.read_u32().await?;
            total += u64::from(b);
            if b >= MAX_FRAME || b > caps.blob || total > caps.total {
                return Err(ReadError::TooLarge(format!(
                    "the worker's answer is larger than the {} it may send (one part at most {})",
                    mb(caps.total),
                    mb(caps.blob as u64)
                )));
            }
            blobs.push(read_frame(r, b).await?);
        }
        Ok((header, blobs))
    };
    match tokio::time::timeout(deadline, rest).await {
        Ok(r) => r,
        Err(_) => Err(ReadError::Stalled(deadline)),
    }
}

/// One message under [`Caps::ANY`] and no deadline (tests, and the round trip of this module).
pub async fn read_message<R: AsyncRead + Unpin>(r: &mut R) -> std::io::Result<(Json, Vec<Vec<u8>>)> {
    read_message_within(r, Caps::ANY, Duration::from_secs(100 * 365 * 86_400)).await.map_err(|e| match e {
        ReadError::Io(e) => e,
        e => std::io::Error::other(e.to_string()),
    })
}

pub async fn write_message<W: AsyncWrite + Unpin>(
    w: &mut W,
    header: &Json,
    blobs: &[Vec<u8>],
) -> std::io::Result<()> {
    let mut header = header.clone();
    if !blobs.is_empty() {
        header["blobs"] = blobs.len().into();
    }
    let data = serde_json::to_vec(&header).map_err(std::io::Error::other)?;
    let len = |n: usize| {
        u32::try_from(n)
            .ok()
            .filter(|n| *n < MAX_FRAME)
            .ok_or_else(|| std::io::Error::other("frame too large"))
    };
    w.write_u32(len(data.len())?).await?;
    w.write_all(&data).await?;
    for b in blobs {
        w.write_u32(len(b.len())?).await?;
        w.write_all(b).await?;
    }
    w.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trip() {
        let mut buf = Vec::new();
        write_message(
            &mut buf,
            &serde_json::json!({"op": "x"}),
            &[b"abc".to_vec(), vec![]],
        )
        .await
        .unwrap();
        let (h, blobs) = read_message(&mut buf.as_slice()).await.unwrap();
        assert_eq!(h["op"], "x");
        assert_eq!(h["blobs"], 2);
        assert_eq!(blobs, vec![b"abc".to_vec(), vec![]]);
    }

    /// ADR-0038: a frame that announces 2 GiB and ends is an error, read as it arrives
    /// (nothing of the announced size is allocated up front).
    #[tokio::test]
    async fn a_frame_cut_short_is_an_error() {
        let mut buf = ((1u32 << 31) - 1).to_be_bytes().to_vec();
        buf.extend_from_slice(b"{\"op\":");
        let e = read_message(&mut buf.as_slice()).await.unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::UnexpectedEof, "{e}");
    }

    /// ADR-0032 SBX-6: each kind of answer has its caps, refused at the announced length.
    #[tokio::test]
    async fn answers_over_their_caps_are_refused_before_they_are_read() {
        let deadline = Duration::from_secs(5);
        // A scan's answer announcing 100 MB.
        let buf = (100u32 << 20).to_be_bytes().to_vec();
        let e = read_message_within(&mut buf.as_slice(), Caps::SMALL, deadline).await.unwrap_err();
        assert!(matches!(&e, ReadError::TooLarge(m) if m.contains("16 MB")), "{e}");
        // A run's answer with too many parts, and one with a part over its cap.
        let mut many = Vec::new();
        write_message(&mut many, &serde_json::json!({"ok": true}), &vec![vec![]; 300]).await.unwrap();
        assert!(matches!(read_message_within(&mut many.as_slice(), Caps::RUN, deadline).await, Err(ReadError::TooLarge(_))));
        let mut big = Vec::new();
        write_message(&mut big, &serde_json::json!({"ok": true}), &[vec![0; 2 << 20]]).await.unwrap();
        assert!(matches!(read_message_within(&mut big.as_slice(), Caps::SMALL, deadline).await, Err(ReadError::TooLarge(_))));
        assert!(read_message_within(&mut big.as_slice(), Caps::RUN, deadline).await.is_ok());
    }

    /// A message that begins and stalls is given up after the deadline, not waited on.
    #[tokio::test]
    async fn a_stalled_answer_is_given_up() {
        let (mut w, mut r) = tokio::io::duplex(64);
        w.write_u32(10).await.unwrap();
        w.write_all(b"{\"o").await.unwrap();
        let t = std::time::Instant::now();
        let e = read_message_within(&mut r, Caps::RUN, Duration::from_millis(200)).await.unwrap_err();
        assert!(matches!(e, ReadError::Stalled(_)), "{e}");
        assert!(t.elapsed() < Duration::from_secs(10));
        drop(w);
    }
}
