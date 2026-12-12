use flate2::read::ZlibDecoder;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::io::Read;

const INVALID: &str = "Invalid or oversized asset bundle.";
const MAX_EXPANDED: usize = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct Index {
    format: String,
    version: u32,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    offset: usize,
    stored_length: usize,
    original_length: usize,
    compression: String,
}

pub fn validate_hab(bytes: &[u8]) -> Result<(), String> {
    metadata(bytes).map(|_| ())
}

pub(in crate::services) fn metadata(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > super::MAX_DOWNLOAD || !bytes.starts_with(b"HAB\0\x01\0\x01\0") || bytes.len() < 20 {
        return Err(INVALID.into());
    }
    let number = |i| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
    let end = 20 + number(8);
    if end + number(16) != bytes.len() || number(12) > 1024 * 1024 {
        return Err(INVALID.into());
    }
    let raw = inflate(&bytes[20..end], number(12))?;
    let index: Index = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
    if index.format != "hab" || index.version != 1 || index.entries.len() > 256 {
        return Err(INVALID.into());
    }
    let mut seen = HashSet::new();
    let mut remaining = MAX_EXPANDED;
    let mut json = None;
    for entry in index.entries {
        if entry.name.contains(['/', '\\', '\0'])
            || !seen.insert(entry.name.clone())
            || entry.original_length > remaining
        {
            return Err(INVALID.into());
        }
        remaining -= entry.original_length;
        let payload = bytes[end..]
            .get(entry.offset..)
            .and_then(|b| b.get(..entry.stored_length))
            .ok_or(INVALID)?;
        let data = match entry.compression.as_str() {
            "none" if entry.original_length == payload.len() => payload.to_vec(),
            "deflate" => inflate(payload, entry.original_length)?,
            _ => return Err(INVALID.into()),
        };
        if entry.name.ends_with(".json") {
            let parsed: Value = serde_json::from_slice(&data).map_err(|_| INVALID)?;
            if !parsed.is_object() || json.replace(parsed).is_some() {
                return Err(INVALID.into());
            }
        } else if !(entry.name.ends_with(".png") && data.starts_with(b"\x89PNG\r\n\x1a\n")) {
            return Err(INVALID.into());
        }
    }
    json.ok_or(INVALID.into())
}

fn inflate(payload: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    ZlibDecoder::new(payload)
        .take(size as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|_| INVALID)?;
    if output.len() != size {
        return Err(INVALID.into());
    }
    Ok(output)
}

pub(super) fn validate_nitro(mut bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > super::MAX_DOWNLOAD {
        return Err(INVALID.into());
    }
    let count = u16::from_be_bytes(*bytes.first_chunk().ok_or(INVALID)?);
    bytes = &bytes[2..];
    if !(1..=256).contains(&count) {
        return Err(INVALID.into());
    }
    let mut remaining = MAX_EXPANDED as u64;
    for _ in 0..count {
        let name_len = u16::from_be_bytes(*bytes.first_chunk().ok_or(INVALID)?) as usize;
        bytes = bytes.get(name_len + 2..).ok_or(INVALID)?;
        let size = u32::from_be_bytes(*bytes.first_chunk().ok_or(INVALID)?) as usize;
        bytes = &bytes[4..];
        let payload = bytes.split_off(..size).ok_or(INVALID)?;
        let length = std::io::copy(&mut ZlibDecoder::new(payload).take(remaining + 1), &mut std::io::sink())
            .map_err(|_| INVALID)?;
        remaining = remaining.checked_sub(length).ok_or(INVALID)?;
    }
    if !bytes.is_empty() {
        return Err(INVALID.into());
    }
    Ok(())
}
