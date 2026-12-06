//! Minimal, dependency-free reader for Android binary XML (AXML).
//!
//! AndroidManifest.xml inside a compiled APK is not textual XML. This parser
//! decodes the chunked resource format used by AAPT/AAPT2. It intentionally
//! reads only structural events and typed attribute values needed by
//! DroidRun; it is not a general-purpose resource compiler.

use anyhow::{bail, Context, Result};

const RES_STRING_POOL: u16 = 0x0001;
const RES_XML: u16 = 0x0003;
const RES_XML_START_ELEMENT: u16 = 0x0102;
const RES_XML_END_ELEMENT: u16 = 0x0103;
const NO_INDEX: u32 = 0xffff_ffff;

pub const TYPE_REFERENCE: u8 = 0x01;
pub const TYPE_STRING: u8 = 0x03;
pub const TYPE_INT_DEC: u8 = 0x10;
pub const TYPE_INT_HEX: u8 = 0x11;
pub const TYPE_INT_BOOLEAN: u8 = 0x12;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    String(String),
    Int(i64),
    Boolean(bool),
    Reference(u32),
    Raw(u8, u32),
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: String,
    pub raw_name: String,
    pub value: Value,
    pub raw_value: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Event {
    Start {
        name: String,
        attributes: Vec<Attribute>,
    },
    End {
        name: String,
    },
}

#[derive(Debug, Clone)]
struct StringPool {
    strings: Vec<String>,
}

impl StringPool {
    fn get(&self, index: u32) -> Option<&str> {
        self.strings.get(index as usize).map(String::as_str)
    }
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn parse_string_pool(data: &[u8], start: usize) -> Result<StringPool> {
    let chunk_type = read_u16(data, start).context("string pool header truncated")?;
    if chunk_type != RES_STRING_POOL {
        bail!("expected string pool chunk, found 0x{chunk_type:04x}");
    }
    let header_size =
        read_u16(data, start + 2).context("string pool header size missing")? as usize;
    let chunk_size = read_u32(data, start + 4).context("string pool chunk size missing")? as usize;
    if chunk_size < header_size || start + chunk_size > data.len() {
        bail!("string pool chunk is out of bounds");
    }
    let count = read_u32(data, start + 8).context("string count missing")? as usize;
    let flags = read_u32(data, start + 16).context("string flags missing")?;
    let strings_start = read_u32(data, start + 20).context("string data offset missing")? as usize;
    let utf8 = flags & 0x100 != 0;
    let offsets_start = start + header_size;
    let data_start = start + strings_start;

    let mut strings = Vec::with_capacity(count.min(65_536));
    for index in 0..count {
        let offset = read_u32(data, offsets_start + index * 4)
            .with_context(|| format!("string offset {index} is missing"))?
            as usize;
        let pos = data_start
            .checked_add(offset)
            .with_context(|| format!("string {index} offset overflows"))?;
        if pos >= start + chunk_size || pos >= data.len() {
            strings.push(String::new());
            continue;
        }
        if utf8 {
            let (_chars_len, p1) = decode_utf8_len(data, pos)?;
            let (byte_len, p2) = decode_utf8_len(data, p1)?;
            let begin = p2;
            let end = begin
                .saturating_add(byte_len)
                .min(start + chunk_size)
                .min(data.len());
            if begin > end {
                strings.push(String::new());
            } else {
                strings.push(String::from_utf8_lossy(&data[begin..end]).to_string());
            }
        } else {
            let mut p = pos;
            let mut chars_len = read_u16(data, p).context("UTF-16 string length missing")? as usize;
            p += 2;
            if chars_len & 0x8000 != 0 {
                let low = read_u16(data, p).context("long UTF-16 string length missing")? as usize;
                chars_len = ((chars_len & 0x7fff) << 16) | low;
                p += 2;
            }
            let end = p
                .saturating_add(chars_len * 2)
                .min(start + chunk_size)
                .min(data.len());
            if p > end {
                strings.push(String::new());
            } else {
                let units: Vec<u16> = data[p..end]
                    .chunks_exact(2)
                    .map(|value| u16::from_le_bytes([value[0], value[1]]))
                    .collect();
                strings.push(String::from_utf16_lossy(&units));
            }
        }
    }
    Ok(StringPool { strings })
}

fn decode_utf8_len(data: &[u8], offset: usize) -> Result<(usize, usize)> {
    let b0 = *data
        .get(offset)
        .context("UTF-8 string length is truncated")? as usize;
    if b0 & 0x80 != 0 {
        let b1 = *data
            .get(offset + 1)
            .context("UTF-8 string length is truncated")? as usize;
        Ok((((b0 & 0x7f) << 8) | b1, offset + 2))
    } else {
        Ok((b0, offset + 1))
    }
}

fn typed_value(data_type: u8, data: u32, pool: &StringPool) -> Value {
    match data_type {
        TYPE_STRING => pool
            .get(data)
            .map(|value| Value::String(value.to_string()))
            .unwrap_or(Value::Null),
        TYPE_REFERENCE => Value::Reference(data),
        TYPE_INT_DEC => Value::Int(data as i32 as i64),
        TYPE_INT_HEX => Value::Int(data as i32 as i64),
        TYPE_INT_BOOLEAN => Value::Boolean(data != 0),
        0x00 => Value::Null,
        other => Value::Raw(other, data),
    }
}

/// Parse the binary AndroidManifest.xml payload into a stream of start/end
/// events. Namespace declarations and comments are ignored.
pub fn parse_manifest(data: &[u8]) -> Result<Vec<Event>> {
    if data.len() < 8 {
        bail!("manifest is too short");
    }
    let root_type = read_u16(data, 0).unwrap_or(0);
    if root_type != RES_XML {
        bail!("manifest does not start with an Android binary XML header");
    }
    let root_header = read_u16(data, 2).unwrap_or(8) as usize;
    let root_size = read_u32(data, 4).unwrap_or(data.len() as u32) as usize;
    let limit = root_size.min(data.len());
    if limit < root_header {
        bail!("manifest chunk size is invalid");
    }

    let mut pool: Option<StringPool> = None;
    let mut events = Vec::new();
    let mut offset = root_header;
    while offset + 8 <= limit {
        let chunk_type = read_u16(data, offset).context("XML chunk type truncated")?;
        let header_size =
            read_u16(data, offset + 2).context("XML chunk header truncated")? as usize;
        let chunk_size = read_u32(data, offset + 4).context("XML chunk size truncated")? as usize;
        if chunk_size < 8 || header_size < 8 || offset + chunk_size > limit {
            if chunk_type == RES_STRING_POOL {
                bail!("manifest string pool has an invalid size");
            }
            break;
        }
        match chunk_type {
            RES_STRING_POOL => {
                pool = Some(parse_string_pool(data, offset)?);
            }
            RES_XML_START_ELEMENT => {
                let pool = pool
                    .as_ref()
                    .context("XML element appears before string pool")?;
                // ResXMLTree_node's header size is 16 (chunk header + line number +
                // comment). The attrExt fields follow immediately after that node.
                if header_size < 16 {
                    bail!("start element header is truncated");
                }
                let ext = offset + 16.min(header_size);
                let name_index = read_u32(data, ext + 4).context("element name missing")?;
                let name = pool.get(name_index).unwrap_or("<unknown>").to_string();
                let attr_start = read_u16(data, ext + 8).unwrap_or(20) as usize;
                let attr_size = read_u16(data, ext + 10).unwrap_or(20) as usize;
                let attr_count = read_u16(data, ext + 12).unwrap_or(0) as usize;
                let attrs_base = ext + attr_start;
                let mut attributes = Vec::with_capacity(attr_count.min(128));
                for index in 0..attr_count {
                    let pos = attrs_base + index * attr_size;
                    if pos + 20 > offset + chunk_size || pos + 20 > data.len() {
                        break;
                    }
                    let name_idx = read_u32(data, pos + 4).unwrap_or(NO_INDEX);
                    let raw_idx = read_u32(data, pos + 8).unwrap_or(NO_INDEX);
                    let raw_name = pool.get(name_idx).unwrap_or("<unknown>").to_string();
                    let raw_value = pool.get(raw_idx).map(str::to_string);
                    let data_type = data[pos + 15];
                    let value_data = read_u32(data, pos + 16).unwrap_or(0);
                    let value = typed_value(data_type, value_data, pool);
                    attributes.push(Attribute {
                        name: raw_name.clone(),
                        raw_name,
                        value,
                        raw_value,
                    });
                }
                events.push(Event::Start { name, attributes });
            }
            RES_XML_END_ELEMENT => {
                let pool = pool
                    .as_ref()
                    .context("XML end element appears before string pool")?;
                if offset + 20 <= data.len() {
                    let name_index = read_u32(data, offset + 20).unwrap_or(NO_INDEX);
                    let name = pool.get(name_index).unwrap_or("<unknown>").to_string();
                    events.push(Event::End { name });
                }
            }
            _ => {}
        }
        offset += chunk_size;
    }
    if events.is_empty() {
        bail!("manifest contains no XML elements");
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_text_xml() {
        let err = parse_manifest(b"<?xml version=\"1.0\"?><manifest/>").unwrap_err();
        assert!(err.to_string().contains("binary XML"));
    }

    #[test]
    fn typed_values_decode() {
        let pool = StringPool {
            strings: vec!["hello".into()],
        };
        assert_eq!(
            typed_value(TYPE_STRING, 0, &pool),
            Value::String("hello".into())
        );
        assert_eq!(
            typed_value(TYPE_REFERENCE, 0x7f010001, &pool),
            Value::Reference(0x7f010001)
        );
        assert_eq!(
            typed_value(TYPE_INT_BOOLEAN, 1, &pool),
            Value::Boolean(true)
        );
        assert_eq!(typed_value(TYPE_INT_DEC, 42, &pool), Value::Int(42));
    }
}
