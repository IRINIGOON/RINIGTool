use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::paths::PortablePaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GvasProperty {
    pub id: String,
    pub path: String,
    pub prop_type: String, // "IntProperty" | "Int64Property" | "UInt32Property" | "FloatProperty" | "DoubleProperty" | "BoolProperty" | "StrProperty"
    pub value: String,
    pub value_offset: usize,
    pub value_len: usize,
    pub size_offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GvasSaveView {
    pub path: String,
    pub save_game_version: u32,
    pub engine_version: String,
    pub save_game_class: String,
    pub properties: Vec<GvasProperty>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GvasPatchEntry {
    pub prop_type: String,
    pub value_offset: usize,
    pub value_len: usize,
    pub size_offset: usize,
    pub new_value: String,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        if self.pos >= self.data.len() {
            return Err("GVAS EOF".to_string());
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        let b = self.read_slice(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let b = self.read_slice(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        let b = self.read_slice(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i64(&mut self) -> Result<i64, String> {
        let b = self.read_slice(8)?;
        Ok(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_u64(&mut self) -> Result<u64, String> {
        let b = self.read_slice(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f32(&mut self) -> Result<f32, String> {
        let b = self.read_slice(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f64(&mut self) -> Result<f64, String> {
        let b = self.read_slice(8)?;
        Ok(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], String> {
        if self.pos + len > self.data.len() {
            return Err("GVAS EOF".to_string());
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }

    fn read_fstring(&mut self) -> Result<String, String> {
        let len = self.read_i32()?;
        if len == 0 {
            return Ok(String::new());
        }
        if len > 0 {
            let n = len as usize;
            if n > 1024 * 1024 {
                return Err("GVAS FString terlalu panjang".to_string());
            }
            let raw = self.read_slice(n)?;
            let trimmed = raw.strip_suffix(&[0]).unwrap_or(raw);
            Ok(String::from_utf8_lossy(trimmed).to_string())
        } else {
            let chars = (-len) as usize;
            if chars > 512 * 1024 {
                return Err("GVAS UTF-16 FString terlalu panjang".to_string());
            }
            let raw = self.read_slice(chars * 2)?;
            let u16s: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let trimmed = u16s.strip_suffix(&[0]).unwrap_or(&u16s);
            Ok(String::from_utf16_lossy(trimmed))
        }
    }
}

pub fn load_gvas_save(path: &Path) -> Result<GvasSaveView, String> {
    let bytes = fs::read(path).map_err(|e| format!("Gagal membaca file GVAS: {e}"))?;
    parse_gvas_bytes(path.to_string_lossy().to_string(), &bytes)
}

fn parse_gvas_bytes(path_str: String, bytes: &[u8]) -> Result<GvasSaveView, String> {
    if bytes.len() < 32 || &bytes[0..4] != b"GVAS" {
        return Err("File bukan format Unreal Engine GVAS (.sav) yang valid (header bukan 'GVAS').".to_string());
    }

    let mut cur = Cursor::new(bytes);
    cur.pos = 4;

    let save_game_version = cur.read_u32()?;
    let _package_version = cur.read_u32()?;
    if save_game_version >= 3 {
        let _ue5_package_version = cur.read_u32()?;
    }

    let eng_major = cur.read_u16()?;
    let eng_minor = cur.read_u16()?;
    let eng_patch = cur.read_u16()?;
    let eng_build = cur.read_u32()?;
    let eng_branch = cur.read_fstring()?;

    let _custom_format_version = cur.read_u32()?;
    let custom_format_count = cur.read_u32()? as usize;
    if custom_format_count > 10_000 {
        return Err("Jumlah custom format GVAS tidak valid.".to_string());
    }
    for _ in 0..custom_format_count {
        let _guid = cur.read_slice(16)?;
        let _ver = cur.read_u32()?;
    }

    let save_game_class = cur.read_fstring()?;
    let engine_version = format!("{eng_major}.{eng_minor}.{eng_patch}-{eng_build} ({eng_branch})");

    let mut properties = Vec::new();
    let _ = read_property_list(&mut cur, "", &mut properties, 0);

    Ok(GvasSaveView {
        path: path_str,
        save_game_version,
        engine_version,
        save_game_class,
        properties,
    })
}

fn read_property_list(
    cur: &mut Cursor,
    prefix: &str,
    out: &mut Vec<GvasProperty>,
    depth: usize,
) -> Result<(), String> {
    if depth > 8 || out.len() > 2000 {
        return Ok(());
    }

    loop {
        if cur.pos + 4 > cur.data.len() {
            break;
        }
        let name = cur.read_fstring()?;
        if name == "None" || name.is_empty() {
            break;
        }
        let prop_type = cur.read_fstring()?;
        let size_offset = cur.pos;
        let size = cur.read_u64()? as usize;

        let full_path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };

        match prop_type.as_str() {
            "BoolProperty" => {
                let value_offset = cur.pos;
                let b = cur.read_u8()?;
                let _has_guid = cur.read_u8()?;
                if _has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: (b != 0).to_string(),
                    value_offset,
                    value_len: 1,
                    size_offset,
                });
            }
            "IntProperty" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let v = cur.read_i32()?;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: v.to_string(),
                    value_offset,
                    value_len: 4,
                    size_offset,
                });
            }
            "UInt32Property" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let v = cur.read_u32()?;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: v.to_string(),
                    value_offset,
                    value_len: 4,
                    size_offset,
                });
            }
            "Int64Property" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let v = cur.read_i64()?;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: v.to_string(),
                    value_offset,
                    value_len: 8,
                    size_offset,
                });
            }
            "FloatProperty" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let v = cur.read_f32()?;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: format!("{v}"),
                    value_offset,
                    value_len: 4,
                    size_offset,
                });
            }
            "DoubleProperty" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let v = cur.read_f64()?;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: format!("{v}"),
                    value_offset,
                    value_len: 8,
                    size_offset,
                });
            }
            "StrProperty" => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let value_offset = cur.pos;
                let s = cur.read_fstring()?;
                let value_len = cur.pos - value_offset;
                out.push(GvasProperty {
                    id: format!("p_{value_offset}"),
                    path: full_path,
                    prop_type,
                    value: s,
                    value_offset,
                    value_len,
                    size_offset,
                });
            }
            "ByteProperty" | "EnumProperty" => {
                let _enum_name = cur.read_fstring()?;
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let _ = cur.read_slice(size)?;
            }
            "StructProperty" => {
                let struct_type = cur.read_fstring()?;
                let _struct_guid = cur.read_slice(16)?;
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let start = cur.pos;
                let end = start + size;
                if end > cur.data.len() {
                    break;
                }
                // Known fixed-layout structs skip safely; custom USTRUCTs contain nested property lists
                let is_fixed = matches!(
                    struct_type.as_str(),
                    "Vector" | "Rotator" | "Quat" | "Guid" | "DateTime" | "LinearColor" | "Color" | "Vector2D"
                );
                if !is_fixed {
                    let _ = read_property_list(cur, &full_path, out, depth + 1);
                }
                cur.pos = end;
            }
            "ArrayProperty" => {
                let _elem_type = cur.read_fstring()?;
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let _ = cur.read_slice(size)?;
            }
            "MapProperty" => {
                let _k_type = cur.read_fstring()?;
                let _v_type = cur.read_fstring()?;
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let _ = cur.read_slice(size)?;
            }
            _ => {
                let has_guid = cur.read_u8()?;
                if has_guid != 0 {
                    let _ = cur.read_slice(16)?;
                }
                let _ = cur.read_slice(size)?;
            }
        }
    }
    Ok(())
}

pub fn apply_gvas_patches(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    patches: &[GvasPatchEntry],
) -> Result<BackupRecord, String> {
    let mut bytes = fs::read(save_path).map_err(|e| format!("Gagal membaca file GVAS: {e}"))?;

    // Apply in descending offset order so variable-length string patches don't shift earlier offsets
    let mut sorted = patches.to_vec();
    sorted.sort_by(|a, b| b.value_offset.cmp(&a.value_offset));

    for p in &sorted {
        match p.prop_type.as_str() {
            "BoolProperty" => {
                if p.value_offset >= bytes.len() {
                    return Err(format!("Offset BoolProperty di luar batas: {}", p.value_offset));
                }
                let b: u8 = if p.new_value.eq_ignore_ascii_case("true") || p.new_value == "1" {
                    1
                } else {
                    0
                };
                bytes[p.value_offset] = b;
            }
            "IntProperty" => {
                if p.value_offset + 4 > bytes.len() {
                    return Err(format!("Offset IntProperty di luar batas: {}", p.value_offset));
                }
                let v: i32 = p
                    .new_value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai Int32 tidak valid: {}", p.new_value))?;
                bytes[p.value_offset..p.value_offset + 4].copy_from_slice(&v.to_le_bytes());
            }
            "UInt32Property" => {
                if p.value_offset + 4 > bytes.len() {
                    return Err(format!("Offset UInt32Property di luar batas: {}", p.value_offset));
                }
                let v: u32 = p
                    .new_value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai UInt32 tidak valid: {}", p.new_value))?;
                bytes[p.value_offset..p.value_offset + 4].copy_from_slice(&v.to_le_bytes());
            }
            "Int64Property" => {
                if p.value_offset + 8 > bytes.len() {
                    return Err(format!("Offset Int64Property di luar batas: {}", p.value_offset));
                }
                let v: i64 = p
                    .new_value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai Int64 tidak valid: {}", p.new_value))?;
                bytes[p.value_offset..p.value_offset + 8].copy_from_slice(&v.to_le_bytes());
            }
            "FloatProperty" => {
                if p.value_offset + 4 > bytes.len() {
                    return Err(format!("Offset FloatProperty di luar batas: {}", p.value_offset));
                }
                let v: f32 = p
                    .new_value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai Float tidak valid: {}", p.new_value))?;
                bytes[p.value_offset..p.value_offset + 4].copy_from_slice(&v.to_le_bytes());
            }
            "DoubleProperty" => {
                if p.value_offset + 8 > bytes.len() {
                    return Err(format!("Offset DoubleProperty di luar batas: {}", p.value_offset));
                }
                let v: f64 = p
                    .new_value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai Double tidak valid: {}", p.new_value))?;
                bytes[p.value_offset..p.value_offset + 8].copy_from_slice(&v.to_le_bytes());
            }
            "StrProperty" => {
                if p.value_offset + p.value_len > bytes.len() || p.size_offset + 8 > bytes.len() {
                    return Err(format!("Offset StrProperty di luar batas: {}", p.value_offset));
                }
                let mut replacement = Vec::new();
                if p.new_value.is_empty() {
                    replacement.extend_from_slice(&0i32.to_le_bytes());
                } else {
                    let mut utf8 = p.new_value.as_bytes().to_vec();
                    utf8.push(0);
                    replacement.extend_from_slice(&(utf8.len() as i32).to_le_bytes());
                    replacement.extend_from_slice(&utf8);
                }
                let new_size = replacement.len() as u64;
                bytes.splice(p.value_offset..p.value_offset + p.value_len, replacement);
                bytes[p.size_offset..p.size_offset + 8].copy_from_slice(&new_size.to_le_bytes());
            }
            _ => {}
        }
    }

    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        &format!("Auto-backup sebelum edit Unreal GVAS ({} property)", sorted.len()),
        "auto",
    )?;

    fs::write(save_path, &bytes).map_err(|e| format!("Gagal menulis file GVAS: {e}"))?;
    Ok(backup_rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_fstr(buf: &mut Vec<u8>, s: &str) {
        let len = (s.len() + 1) as i32;
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
        buf.push(0);
    }

    #[test]
    fn parse_synthetic_gvas_properties() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GVAS");
        buf.extend_from_slice(&2u32.to_le_bytes()); // save_game_version
        buf.extend_from_slice(&522u32.to_le_bytes()); // package_version
        buf.extend_from_slice(&4u16.to_le_bytes()); // major
        buf.extend_from_slice(&27u16.to_le_bytes()); // minor
        buf.extend_from_slice(&2u16.to_le_bytes()); // patch
        buf.extend_from_slice(&12345u32.to_le_bytes()); // build
        push_fstr(&mut buf, "++UE4+Release-4.27");
        buf.extend_from_slice(&3u32.to_le_bytes()); // custom_format_version
        buf.extend_from_slice(&0u32.to_le_bytes()); // custom_format_count
        push_fstr(&mut buf, "/Game/BP_MySaveGame.BP_MySaveGame_C");

        // IntProperty: PlayerGold = 1500
        push_fstr(&mut buf, "PlayerGold");
        push_fstr(&mut buf, "IntProperty");
        buf.extend_from_slice(&4u64.to_le_bytes());
        buf.push(0); // no guid
        buf.extend_from_slice(&1500i32.to_le_bytes());

        // BoolProperty: HardMode = true
        push_fstr(&mut buf, "HardMode");
        push_fstr(&mut buf, "BoolProperty");
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf.push(1);
        buf.push(0);

        push_fstr(&mut buf, "None");

        let view = parse_gvas_bytes("test.sav".to_string(), &buf).expect("parse gvas ok");
        assert_eq!(view.properties.len(), 2);
        assert_eq!(view.properties[0].path, "PlayerGold");
        assert_eq!(view.properties[0].value, "1500");
        assert_eq!(view.properties[1].path, "HardMode");
        assert_eq!(view.properties[1].value, "true");
    }
}
