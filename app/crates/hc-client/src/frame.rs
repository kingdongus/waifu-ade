//! Framed mode: `[channel u32 LE][kind u8][len u32 LE][payload]`, payload ≤ 16 MiB.
//! Channel 0 carries JSON-RPC; other channels are streams.

use std::io::{self, Read, Write};

pub const HEADER: usize = 9;
pub const MAX_PAYLOAD: usize = 16 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Channel 0: one JSON-RPC message. Other channels: stream bytes.
    Data = 0,
    /// u32 LE: bytes the receiver consumed.
    Credit = 1,
    /// The channel is over (from the core: a JSON reason).
    Close = 2,
    /// u16 LE cols, u16 LE rows.
    Resize = 3,
    /// Viewer → core: 1 gained focus, 0 lost it.
    Focus = 4,
    /// Viewer → core: JSON display facts.
    Facts = 5,
    /// Viewer → core: terminal-generated replies, not human activity.
    AutomaticInput = 6,
}

impl Kind {
    pub fn from_u8(b: u8) -> Option<Kind> {
        Some(match b {
            0 => Kind::Data,
            1 => Kind::Credit,
            2 => Kind::Close,
            3 => Kind::Resize,
            4 => Kind::Focus,
            5 => Kind::Facts,
            6 => Kind::AutomaticInput,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub channel: u32,
    /// Raw kind byte: unknown kinds are kept so a reader can skip them.
    pub kind: u8,
    pub payload: Vec<u8>,
}

pub fn encode(channel: u32, kind: Kind, payload: &[u8]) -> io::Result<Vec<u8>> {
    if payload.len() > MAX_PAYLOAD {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "frame payload over 16 MiB"));
    }
    let mut buf = Vec::with_capacity(HEADER + payload.len());
    buf.extend_from_slice(&channel.to_le_bytes());
    buf.push(kind as u8);
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    Ok(buf)
}

pub fn write(w: &mut impl Write, channel: u32, kind: Kind, payload: &[u8]) -> io::Result<()> {
    w.write_all(&encode(channel, kind, payload)?)
}

/// Reads one frame; `Ok(None)` on a clean end of stream between frames.
pub fn read(r: &mut impl Read) -> io::Result<Option<Frame>> {
    let mut head = [0u8; HEADER];
    let mut got = 0;
    while got < HEADER {
        match r.read(&mut head[got..])? {
            0 if got == 0 => return Ok(None),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => got += n,
        }
    }
    let channel = u32::from_le_bytes(head[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[5..9].try_into().unwrap()) as usize;
    if len > MAX_PAYLOAD {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("frame payload of {len} bytes over 16 MiB")));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok(Some(Frame { channel, kind: head[4], payload }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_eof() {
        let mut buf = encode(7, Kind::Resize, &[80, 0, 24, 0]).unwrap();
        buf.extend(encode(0, Kind::Data, b"{}").unwrap());
        let mut r = &buf[..];
        assert_eq!(read(&mut r).unwrap(), Some(Frame { channel: 7, kind: 3, payload: vec![80, 0, 24, 0] }));
        assert_eq!(read(&mut r).unwrap().unwrap().payload, b"{}");
        assert_eq!(read(&mut r).unwrap(), None);
    }

    #[test]
    fn truncated_header_is_an_error() {
        let buf = encode(1, Kind::Data, b"abc").unwrap();
        assert!(read(&mut &buf[..4]).is_err());
    }

    #[test]
    fn oversized_payload_rejected() {
        let mut head = [0u8; HEADER];
        head[5..9].copy_from_slice(&((MAX_PAYLOAD as u32) + 1).to_le_bytes());
        assert_eq!(read(&mut &head[..]).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }
}
