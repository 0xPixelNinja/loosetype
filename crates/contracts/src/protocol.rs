//! How the app talks to a speech engine: frames over the worker's stdin and stdout.
//!
//! A frame is `u32` header length, JSON header, `u32` payload length, payload. Numbers are little
//! endian. Only `transcribe` and `detect` have a payload: 16 kHz mono `f32` samples.
//!
//! The host sends `hello` first and the worker answers `ready`. Requests run one at a time, but
//! `cancel` and `shutdown` may arrive during one, so the worker reads stdin on its own thread. A
//! worker ends when stdin closes. It keeps stdout for frames before native code loads, sends
//! stray prints to stderr, writes no user text there, and never uses the network.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    EngineFile, EngineId, Error, ErrorCode, Guess, LanguageTag, PackId, Private, Result, limits,
};

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_HEADER_BYTES: u32 = 256 * 1024;
/// The longest dictation with its tail, and room to spare.
pub const MAX_PAYLOAD_BYTES: u32 = (limits::MAX_DICTATION_MS / 1000 + 10) * limits::SAMPLE_RATE * 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostMessage {
    Hello {
        protocol: u16,
    },
    Load {
        id: u32,
        pack: PackId,
        files: Vec<EngineFile>,
        threads: u16,
    },
    Transcribe {
        id: u32,
        languages: Vec<LanguageTag>,
        phrases: Vec<Private<String>>,
    },
    /// Which of `languages` is spoken. Only after a `load` of a language detector.
    Detect {
        id: u32,
        languages: Vec<LanguageTag>,
    },
    /// The worker still answers the cancelled request, with `cancelled`.
    Cancel {
        id: u32,
    },
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerMessage {
    Ready {
        protocol: u16,
        engine: EngineId,
        engine_version: String,
    },
    Loaded {
        id: u32,
        took_ms: u32,
    },
    Result {
        id: u32,
        text: Private<String>,
        language: LanguageTag,
        took_ms: u32,
    },
    Detected {
        id: u32,
        guess: Option<Guess>,
        took_ms: u32,
    },
    /// `id` is `None` when the fault belongs to no request.
    Error {
        id: Option<u32>,
        code: ErrorCode,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame<T> {
    pub message: T,
    pub payload: Private<Vec<u8>>,
}

pub fn write_frame<T: Serialize>(out: &mut impl Write, message: &T, payload: &[u8]) -> Result<()> {
    let header = serde_json::to_vec(message).map_err(protocol_error)?;
    let header_len = checked_len(header.len(), MAX_HEADER_BYTES)?;
    let payload_len = checked_len(payload.len(), MAX_PAYLOAD_BYTES)?;
    out.write_all(&header_len.to_le_bytes())
        .and_then(|()| out.write_all(&header))
        .and_then(|()| out.write_all(&payload_len.to_le_bytes()))
        .and_then(|()| out.write_all(payload))
        .and_then(|()| out.flush())
        .map_err(|e| Error::with_detail(ErrorCode::EngineCrashed, e))
}

/// `None` when the other side closed the pipe between two frames.
pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> Result<Option<Frame<T>>> {
    let Some(header_len) = read_len(input, MAX_HEADER_BYTES)? else {
        return Ok(None);
    };
    let header = read_bytes(input, header_len)?;
    let message = serde_json::from_slice(&header).map_err(protocol_error)?;
    let payload_len =
        read_len(input, MAX_PAYLOAD_BYTES)?.ok_or(Error::new(ErrorCode::EngineProtocol))?;
    let payload = Private::new(read_bytes(input, payload_len)?);
    Ok(Some(Frame { message, payload }))
}

pub fn samples_to_bytes(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

pub fn bytes_to_samples(bytes: &[u8]) -> Result<Vec<f32>> {
    let (samples, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(ErrorCode::EngineProtocol.into());
    }
    Ok(samples.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

fn protocol_error(e: impl std::fmt::Display) -> Error {
    Error::with_detail(ErrorCode::EngineProtocol, e)
}

fn checked_len(len: usize, max: u32) -> Result<u32> {
    u32::try_from(len)
        .ok()
        .filter(|len| *len <= max)
        .ok_or(ErrorCode::EngineProtocol.into())
}

fn read_len(input: &mut impl Read, max: u32) -> Result<Option<u32>> {
    let mut bytes = [0; 4];
    let mut filled = 0;
    while filled < bytes.len() {
        match input.read(&mut bytes[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(ErrorCode::EngineProtocol.into()),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(protocol_error(e)),
        }
    }
    let len = u32::from_le_bytes(bytes);
    if len > max {
        Err(ErrorCode::EngineProtocol.into())
    } else {
        Ok(Some(len))
    }
}

fn read_bytes(input: &mut impl Read, len: u32) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input
        .take(u64::from(len))
        .read_to_end(&mut bytes)
        .map_err(protocol_error)?;
    if bytes.len() == len as usize {
        Ok(bytes)
    } else {
        Err(ErrorCode::EngineProtocol.into())
    }
}
