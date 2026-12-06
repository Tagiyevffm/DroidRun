//! Reader for Android's compiled resource table (resources.arsc).
//!
//! Only value entries are decoded. This is sufficient to resolve the
//! application label/icon and is deliberately forgiving: third-party APKs are
//! produced by many AAPT versions and a single unusual config must not make
//! the whole analyzer fail.

use anyhow::{bail, Context, Result};
use std::collections::HashMap;

const RES_TABLE: u16 = 0x0002;
const RES_STRING_POOL: u16 = 0x0001;
const RES_TABLE_PACKAGE: u16 = 0x0200;
const RES_TABLE_TYPE: u16 = 0x0201;

const FLAG_SPARSE: u8 = 0x01;
const FLAG_OFFSET16: u8 = 0x02;

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub language: String,
    pub country: String,
    pub density: u16,
}

impl Config {
    pub fn is_default_locale(&self) -> bool {
        self.language.is_empty() && self.country.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct Value {
    pub data_type: u8,
    pub data: u32,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub config: Config,
    pub value: Value,
    pub complex: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Resources {
    pub entries: HashMap<u32, Vec<Entry>>,
    pub global_strings: Vec<String>,
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn parse_string_pool(data: &[u8], start: usize) -> Result<Vec<String>> {
    if u16_at(data, start) != Some(RES_STRING_POOL) {
        bail!("resource string pool is invalid");
    }
    let header_size = u16_at(data, start + 2).unwrap_or(28) as usize;
    let chunk_size = u32_at(data, start + 4).unwrap_or(0) as usize;
    if chunk_size < header_size || start + chunk_size > data.len() {
        bail!("resource string pool is out of bounds");
    }
    let count = u32_at(data, start + 8).unwrap_or(0) as usize;
    let flags = u32_at(data, start + 16).unwrap_or(0);
    let data_start = start + u32_at(data, start + 20).unwrap_or(header_size as u32) as usize;
    let utf8 = flags & 0x100 != 0;
    let mut out = Vec::with_capacity(count.min(262_144));
    for i in 0..count {
        let off = u32_at(data, start + header_size + i * 4)
            .with_context(|| format!("resource string offset {i} missing"))?
            as usize;
        let pos = data_start.saturating_add(off);
        if pos >= start + chunk_size || pos >= data.len() {
            out.push(String::new());
            continue;
        }
        if utf8 {
            let mut p = pos;
            let l0 = *data.get(p).unwrap_or(&0) as usize;
            p += 1;
            let byte_len = if l0 & 0x80 != 0 {
                let l1 = *data.get(p).unwrap_or(&0) as usize;
                p += 1;
                ((l0 & 0x7f) << 8) | l1
            } else {
                l0
            };
            let u0 = *data.get(p).unwrap_or(&0) as usize;
            p += 1;
            if u0 & 0x80 != 0 {
                p += 1;
            }
            let end = (p + byte_len).min(start + chunk_size).min(data.len());
            out.push(String::from_utf8_lossy(&data[p..end]).to_string());
        } else {
            let raw_len = u16_at(data, pos).unwrap_or(0) as usize;
            let (chars, p) = if raw_len & 0x8000 != 0 {
                let low = u16_at(data, pos + 2).unwrap_or(0) as usize;
                (((raw_len & 0x7fff) << 16) | low, pos + 4)
            } else {
                (raw_len, pos + 2)
            };
            let end = (p + chars * 2).min(start + chunk_size).min(data.len());
            let units: Vec<u16> = data[p..end]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            out.push(String::from_utf16_lossy(&units));
        }
    }
    Ok(out)
}

fn parse_config(data: &[u8], start: usize, header_size: usize) -> Config {
    let size = u32_at(data, start).unwrap_or(0) as usize;
    let bytes = data
        .get(start..(start + size.max(4).min(header_size.saturating_sub(20)).max(4)))
        .unwrap_or(&[]);
    if bytes.len() < 16 {
        return Config::default();
    }
    let language = String::from_utf8_lossy(&bytes[8..10])
        .trim_matches('\0')
        .to_string();
    let country = String::from_utf8_lossy(&bytes[10..12])
        .trim_matches('\0')
        .to_string();
    let density = u16::from_le_bytes([bytes[14], bytes[15]]);
    Config {
        language,
        country,
        density,
    }
}

/// Parse a resources.arsc payload.
pub fn parse_resources(data: &[u8]) -> Result<Resources> {
    if data.len() < 12 {
        bail!("resources.arsc is too short");
    }
    if u16_at(data, 0) != Some(RES_TABLE) {
        bail!("resources.arsc has an invalid header");
    }
    let header_size = u16_at(data, 2).unwrap_or(12) as usize;
    let total = (u32_at(data, 4).unwrap_or(data.len() as u32) as usize).min(data.len());
    let mut offset = header_size.max(12);
    let mut resources = Resources::default();
    let mut chunk_count = 0usize;
    while offset + 8 <= total && chunk_count < 100_000 {
        chunk_count += 1;
        let chunk_type = u16_at(data, offset).unwrap_or(0);
        let chunk_header = u16_at(data, offset + 2).unwrap_or(8) as usize;
        let chunk_size = u32_at(data, offset + 4).unwrap_or(8) as usize;
        if chunk_size < 8 || chunk_header < 8 || offset + chunk_size > total {
            break;
        }
        if chunk_type == RES_STRING_POOL && resources.global_strings.is_empty() {
            resources.global_strings = parse_string_pool(data, offset).unwrap_or_default();
        } else if chunk_type == RES_TABLE_PACKAGE {
            parse_package(data, offset, chunk_header, chunk_size, &mut resources);
        }
        offset += chunk_size;
    }
    if resources.entries.is_empty() {
        bail!("resources.arsc contains no value entries");
    }
    Ok(resources)
}

fn parse_package(
    data: &[u8],
    pkg_start: usize,
    pkg_header: usize,
    pkg_size: usize,
    resources: &mut Resources,
) {
    let pkg_end = (pkg_start + pkg_size).min(data.len());
    if pkg_header < 288 || pkg_start + 288 > pkg_end {
        return;
    }
    let package_id = u32_at(data, pkg_start + 8).unwrap_or(0x7f) as u32;
    // ResTable_package fields are stable: typeStrings at +268, keyStrings at +276.
    let type_strings_off = u32_at(data, pkg_start + 268).unwrap_or(0) as usize;
    let key_strings_off = u32_at(data, pkg_start + 276).unwrap_or(0) as usize;
    let type_strings = if type_strings_off > 0 {
        parse_string_pool(data, pkg_start + type_strings_off).unwrap_or_default()
    } else {
        Vec::new()
    };
    let _key_strings = if key_strings_off > 0 {
        parse_string_pool(data, pkg_start + key_strings_off).unwrap_or_default()
    } else {
        Vec::new()
    };
    let type_id_offset = if pkg_header >= 288 {
        u32_at(data, pkg_start + 284).unwrap_or(0) as u8
    } else {
        0
    };

    let mut offset = pkg_start + pkg_header.max(8);
    let mut guard = 0usize;
    while offset + 8 <= pkg_end && guard < 100_000 {
        guard += 1;
        let chunk_type = u16_at(data, offset).unwrap_or(0);
        let header_size = u16_at(data, offset + 2).unwrap_or(8) as usize;
        let chunk_size = u32_at(data, offset + 4).unwrap_or(8) as usize;
        if chunk_size < 8 || header_size < 8 || offset + chunk_size > pkg_end {
            break;
        }
        if chunk_type == RES_TABLE_TYPE {
            let type_id = data.get(offset + 8).copied().unwrap_or(0);
            let flags = data.get(offset + 9).copied().unwrap_or(0);
            let entry_count = u32_at(data, offset + 12).unwrap_or(0) as usize;
            let entries_start = u32_at(data, offset + 16).unwrap_or(0) as usize;
            let config = parse_config(data, offset + 20, header_size);
            let offsets_base = offset + header_size;
            let actual_type_id = type_id.wrapping_add(type_id_offset);
            if type_id == 0 || entry_count > 1_000_000 {
                offset += chunk_size;
                continue;
            }
            let mut parsed = 0usize;
            for i in 0..entry_count {
                let (entry_index, rel_offset) = if flags & FLAG_SPARSE != 0 {
                    let pos = offsets_base + i * 4;
                    if pos + 4 > offset + chunk_size {
                        break;
                    }
                    let idx = u16_at(data, pos).unwrap_or(0) as usize;
                    let off = u16_at(data, pos + 2).unwrap_or(0xffff) as usize * 4;
                    (idx, off)
                } else if flags & FLAG_OFFSET16 != 0 {
                    let pos = offsets_base + i * 2;
                    if pos + 2 > offset + chunk_size {
                        break;
                    }
                    (i, u16_at(data, pos).unwrap_or(0xffff) as usize * 4)
                } else {
                    let pos = offsets_base + i * 4;
                    if pos + 4 > offset + chunk_size {
                        break;
                    }
                    (i, u32_at(data, pos).unwrap_or(u32::MAX) as usize)
                };
                if rel_offset == 0 || rel_offset == u32::MAX as usize || rel_offset == 0xffff {
                    continue;
                }
                let entry_pos = offset + entries_start + rel_offset;
                if entry_pos + 8 > pkg_end {
                    continue;
                }
                let entry_size = u16_at(data, entry_pos).unwrap_or(8) as usize;
                let entry_flags = u16_at(data, entry_pos + 2).unwrap_or(0);
                let complex = entry_flags & 1 != 0;
                if complex {
                    continue;
                }
                let value_pos = entry_pos + entry_size.max(8);
                if value_pos + 8 > pkg_end {
                    continue;
                }
                let data_type = data[value_pos + 3];
                let value_data = u32_at(data, value_pos + 4).unwrap_or(0);
                let res_id = (package_id << 24)
                    | ((actual_type_id as u32) << 16)
                    | (entry_index as u32 & 0xffff);
                resources.entries.entry(res_id).or_default().push(Entry {
                    config: config.clone(),
                    value: Value {
                        data_type,
                        data: value_data,
                    },
                    complex,
                });
                parsed += 1;
                if parsed > 500_000 {
                    break;
                }
            }
        }
        offset += chunk_size;
    }
    let _ = type_strings;
}

impl Resources {
    pub fn resolve_reference(&self, id: u32) -> Option<u32> {
        self.resolve_reference_inner(id, 0)
    }

    fn resolve_reference_inner(&self, id: u32, depth: usize) -> Option<u32> {
        if depth > 8 {
            return None;
        }
        let entries = self.entries.get(&id)?;
        let entry = entries
            .iter()
            .find(|entry| entry.config.is_default_locale() && !entry.complex)
            .or_else(|| entries.iter().find(|entry| !entry.complex))?;
        if entry.value.data_type == 0x01 {
            self.resolve_reference_inner(entry.value.data, depth + 1)
        } else {
            Some(entry.value.data)
        }
    }

    pub fn string(&self, id: u32) -> Option<String> {
        let data = self.resolve_reference(id)?;
        self.global_strings
            .get(data as usize)
            .cloned()
            .filter(|s| !s.is_empty())
    }

    pub fn value(&self, id: u32) -> Option<Value> {
        let entries = self.entries.get(&id)?;
        let entry = entries
            .iter()
            .find(|entry| entry.config.is_default_locale() && !entry.complex)
            .or_else(|| entries.iter().find(|entry| !entry.complex))?;
        Some(entry.value.clone())
    }

    /// Select a raster icon path. APKs commonly contain adaptive-icon XML at
    /// high densities while still shipping PNG/WebP fallbacks. We prefer a
    /// raster file so it can be shown by the desktop UI and used as a window
    /// icon.
    pub fn icon_path(&self, id: u32) -> Option<String> {
        self.icon_path_inner(id, 0)
    }

    fn icon_path_inner(&self, id: u32, depth: usize) -> Option<String> {
        if depth > 8 {
            return None;
        }
        let entries = self.entries.get(&id)?;
        let mut candidates: Vec<(&Entry, String)> = Vec::new();
        for entry in entries {
            if entry.complex || entry.value.data_type != 0x03 {
                continue;
            }
            let Some(path) = self.global_strings.get(entry.value.data as usize) else {
                continue;
            };
            let lower = path.to_ascii_lowercase();
            if lower.ends_with(".png")
                || lower.ends_with(".webp")
                || lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
            {
                candidates.push((entry, path.clone()));
            }
        }
        if candidates.is_empty() {
            for entry in entries {
                if !entry.complex && entry.value.data_type == 0x01 {
                    if let Some(found) = self.icon_path_inner(entry.value.data, depth + 1) {
                        return Some(found);
                    }
                }
            }
            return None;
        }
        candidates.sort_by_key(|(entry, path)| {
            (
                !entry.config.is_default_locale(),
                std::cmp::Reverse(entry.config.density),
                if path.to_ascii_lowercase().contains("xxxhdpi") {
                    4
                } else if path.to_ascii_lowercase().contains("xxhdpi") {
                    3
                } else if path.to_ascii_lowercase().contains("xhdpi") {
                    2
                } else if path.to_ascii_lowercase().contains("hdpi") {
                    1
                } else {
                    0
                },
            )
        });
        Some(candidates[0].1.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage() {
        assert!(parse_resources(b"not a resource table").is_err());
    }
}
