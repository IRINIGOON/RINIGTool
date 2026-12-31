use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::lzstring;
use crate::paths::PortablePaths;
use base64::Engine;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniversalSaveView {
    pub path: String,
    pub codec: String, // "json" | "url_encoded_json" | "lzstring_base64_json" | "zlib_json" | "gzip_json" | "deflate_json" | "base64_json" | "text" | "hex_readonly"
    pub editable: bool,
    pub size_bytes: usize,
    pub json_content: Option<Value>,
    pub text_content: Option<String>,
    pub hex_preview: Option<String>,
}

pub fn inspect_universal_save(path: &Path) -> Result<UniversalSaveView, String> {
    let bytes = fs::read(path).map_err(|e| format!("Gagal membaca file: {e}"))?;
    let size_bytes = bytes.len();

    // 1. Plain JSON
    if let Ok(s) = std::str::from_utf8(&bytes) {
        let trimmed = s.trim_start_matches('\u{feff}').trim();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                return Ok(UniversalSaveView {
                    path: path.to_string_lossy().to_string(),
                    codec: "json".to_string(),
                    editable: true,
                    size_bytes,
                    json_content: Some(val),
                    text_content: None,
                    hex_preview: None,
                });
            }
        }

        // 1b. URL-encoded JSON (TyranoScript / TyranoBuilder *_tyrano_*.sav, *_sf.sav)
        if trimmed.starts_with("%7B")
            || trimmed.starts_with("%7b")
            || trimmed.starts_with("%5B")
            || trimmed.starts_with("%5b")
        {
            if let Some(decoded) = percent_decode_utf8(trimmed) {
                if let Ok(val) =
                    serde_json::from_str::<Value>(decoded.trim_start_matches('\u{feff}'))
                {
                    return Ok(UniversalSaveView {
                        path: path.to_string_lossy().to_string(),
                        codec: "url_encoded_json".to_string(),
                        editable: true,
                        size_bytes,
                        json_content: Some(val),
                        text_content: None,
                        hex_preview: None,
                    });
                }
            }
        }
    }

    // 2. Gzip -> JSON
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut dec = GzDecoder::new(&bytes[..]);
        let mut out = String::new();
        if dec.read_to_string(&mut out).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(out.trim_start_matches('\u{feff}')) {
                return Ok(UniversalSaveView {
                    path: path.to_string_lossy().to_string(),
                    codec: "gzip_json".to_string(),
                    editable: true,
                    size_bytes,
                    json_content: Some(val),
                    text_content: None,
                    hex_preview: None,
                });
            }
        }
    }

    // 3. Zlib -> JSON
    {
        let mut dec = ZlibDecoder::new(&bytes[..]);
        let mut out = String::new();
        if dec.read_to_string(&mut out).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(out.trim_start_matches('\u{feff}')) {
                return Ok(UniversalSaveView {
                    path: path.to_string_lossy().to_string(),
                    codec: "zlib_json".to_string(),
                    editable: true,
                    size_bytes,
                    json_content: Some(val),
                    text_content: None,
                    hex_preview: None,
                });
            }
        }
    }

    // 4. Raw Deflate -> JSON
    {
        let mut dec = DeflateDecoder::new(&bytes[..]);
        let mut out = String::new();
        if dec.read_to_string(&mut out).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(out.trim_start_matches('\u{feff}')) {
                return Ok(UniversalSaveView {
                    path: path.to_string_lossy().to_string(),
                    codec: "deflate_json".to_string(),
                    editable: true,
                    size_bytes,
                    json_content: Some(val),
                    text_content: None,
                    hex_preview: None,
                });
            }
        }
    }

    // 5. Base64 -> JSON
    if let Ok(s) = std::str::from_utf8(&bytes) {
        let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(&cleaned) {
            if let Ok(dec_str) = std::str::from_utf8(&decoded) {
                if let Ok(val) = serde_json::from_str::<Value>(dec_str.trim_start_matches('\u{feff}'))
                {
                    return Ok(UniversalSaveView {
                        path: path.to_string_lossy().to_string(),
                        codec: "base64_json".to_string(),
                        editable: true,
                        size_bytes,
                        json_content: Some(val),
                        text_content: None,
                        hex_preview: None,
                    });
                }
            }
        }

        // 6. LZString Base64 -> JSON
        if let Ok(decompressed) = lzstring::decompress_from_base64(&cleaned) {
            if let Ok(val) =
                serde_json::from_str::<Value>(decompressed.trim_start_matches('\u{feff}'))
            {
                return Ok(UniversalSaveView {
                    path: path.to_string_lossy().to_string(),
                    codec: "lzstring_base64_json".to_string(),
                    editable: true,
                    size_bytes,
                    json_content: Some(val),
                    text_content: None,
                    hex_preview: None,
                });
            }
        }

        // 7. Plain UTF-8 text (INI, XML, cfg, ES3 plain, etc.)
        let printable_ratio = s
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\r' || *c == '\t')
            .count() as f64
            / s.chars().count().max(1) as f64;
        if printable_ratio > 0.92 {
            return Ok(UniversalSaveView {
                path: path.to_string_lossy().to_string(),
                codec: "text".to_string(),
                editable: true,
                size_bytes,
                json_content: None,
                text_content: Some(s.to_string()),
                hex_preview: None,
            });
        }
    }

    // 8. Binary fallback (safe hex preview of first 4 KB)
    let preview_len = bytes.len().min(4096);
    let mut hex_lines = Vec::new();
    for (i, chunk) in bytes[..preview_len].chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02X}")).collect();
        let ascii: String = chunk
            .iter()
            .map(|&b| {
                if (0x20..=0x7e).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            })
            .collect();
        hex_lines.push(format!("{:08X}  {:<47}  |{}|", i * 16, hex.join(" "), ascii));
    }

    Ok(UniversalSaveView {
        path: path.to_string_lossy().to_string(),
        codec: "hex_readonly".to_string(),
        editable: false,
        size_bytes,
        json_content: None,
        text_content: None,
        hex_preview: Some(hex_lines.join("\n")),
    })
}

pub fn save_universal_file(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    codec: &str,
    json_content: Option<Value>,
    text_content: Option<String>,
) -> Result<BackupRecord, String> {
    let encoded: Vec<u8> = match codec {
        "json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            serde_json::to_string_pretty(&val)
                .map_err(|e| e.to_string())?
                .into_bytes()
        }
        "url_encoded_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            percent_encode_tyrano(&raw).into_bytes()
        }
        "base64_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            base64::engine::general_purpose::STANDARD
                .encode(raw.as_bytes())
                .into_bytes()
        }
        "lzstring_base64_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            lzstring::compress_to_base64(&raw).into_bytes()
        }
        "zlib_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())?
        }
        "gzip_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            let mut enc = GzEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())?
        }
        "deflate_json" => {
            let val = json_content.ok_or("Konten JSON kosong")?;
            let raw = serde_json::to_string(&val).map_err(|e| e.to_string())?;
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw.as_bytes()).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())?
        }
        "text" => text_content
            .ok_or("Konten teks kosong")?
            .into_bytes(),
        other => return Err(format!("Codec tidak dapat ditulis: {other}")),
    };

    // Mandatory auto-backup before writing!
    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        &format!("Auto-backup Universal Editor ({codec})"),
        "auto",
    )?;

    fs::write(save_path, encoded).map_err(|e| format!("Gagal menyimpan file: {e}"))?;
    Ok(backup_rec)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            // Support legacy JS escape() UTF-16 sequences: %uXXXX (including UTF-16 surrogate pairs like emoji!)
            if i + 5 < bytes.len() && (bytes[i + 1] == b'u' || bytes[i + 1] == b'U') {
                if let (Some(h0), Some(h1), Some(h2), Some(h3)) = (
                    hex_val(bytes[i + 2]),
                    hex_val(bytes[i + 3]),
                    hex_val(bytes[i + 4]),
                    hex_val(bytes[i + 5]),
                ) {
                    let code_unit = ((h0 as u16) << 12)
                        | ((h1 as u16) << 8)
                        | ((h2 as u16) << 4)
                        | (h3 as u16);
                    // High surrogate (0xD800..=0xDBFF) paired with following low surrogate (%uDC00..=%uDFFF)
                    if (0xD800..=0xDBFF).contains(&code_unit)
                        && i + 11 < bytes.len()
                        && bytes[i + 6] == b'%'
                        && (bytes[i + 7] == b'u' || bytes[i + 7] == b'U')
                    {
                        if let (Some(l0), Some(l1), Some(l2), Some(l3)) = (
                            hex_val(bytes[i + 8]),
                            hex_val(bytes[i + 9]),
                            hex_val(bytes[i + 10]),
                            hex_val(bytes[i + 11]),
                        ) {
                            let low_unit = ((l0 as u16) << 12)
                                | ((l1 as u16) << 8)
                                | ((l2 as u16) << 4)
                                | (l3 as u16);
                            if (0xDC00..=0xDFFF).contains(&low_unit) {
                                let cp = 0x10000
                                    + (((code_unit as u32) - 0xD800) << 10)
                                    + ((low_unit as u32) - 0xDC00);
                                if let Some(ch) = char::from_u32(cp) {
                                    let mut utf8_buf = [0u8; 4];
                                    out.extend_from_slice(ch.encode_utf8(&mut utf8_buf).as_bytes());
                                    i += 12;
                                    continue;
                                }
                            }
                        }
                    }
                    if let Some(ch) = char::from_u32(code_unit as u32) {
                        let mut utf8_buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut utf8_buf).as_bytes());
                        i += 6;
                        continue;
                    }
                }
            }
            if i + 2 < bytes.len() {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
            }
            // Keep literal '%' if not a valid escape sequence
            out.push(b'%');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Encodes JSON identically to JavaScript's `encodeURIComponent` (used by TyranoScript `.sav`).
pub fn percent_encode_tyrano(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        let is_unreserved = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if is_unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encoded_json_roundtrip_tyrano() {
        let sample = r#"{"system":{"autosave":false},"cg_view":{"cg1":"on","title":"海月亭"}}"#;
        let encoded = percent_encode_tyrano(sample);
        assert!(encoded.starts_with("%7B%22system%22%3A"));

        let tmp = std::env::temp_dir().join(format!("rinig_tyrano_{}.sav", uuid::Uuid::new_v4()));
        fs::write(&tmp, &encoded).unwrap();
        let view = inspect_universal_save(&tmp).unwrap();
        assert_eq!(view.codec, "url_encoded_json");
        assert!(view.editable);
        assert_eq!(
            view.json_content.as_ref().unwrap()["cg_view"]["title"],
            "海月亭"
        );
        let reencoded = percent_encode_tyrano(
            &serde_json::to_string(view.json_content.as_ref().unwrap()).unwrap(),
        );
        let decoded_again = percent_decode_utf8(&reencoded).unwrap();
        let parsed_again: Value = serde_json::from_str(&decoded_again).unwrap();
        assert_eq!(parsed_again["cg_view"]["cg1"], "on");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn url_encoded_json_decodes_js_escape_u_sequences() {
        // Matches real TyranoScript saves containing %u7531%u82BD and UTF-16 emoji surrogate pairs (%uD83D%uDE00)
        let legacy = "%7B%22kind%22%3A%22save%22%2C%22name%22%3A%22%u7531%u82BD%uD83D%uDE00%22%2C%22gold%22%3A500%7D";
        let decoded = percent_decode_utf8(legacy).unwrap();
        let val: Value = serde_json::from_str(&decoded).unwrap();
        assert_eq!(val["name"], "由芽😀");
        assert_eq!(val["gold"], 500);
    }
}
