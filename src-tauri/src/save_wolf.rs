use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::paths::PortablePaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WolfIntMatch {
    pub offset: usize,
    pub offset_hex: String,
    pub value: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WolfSaveView {
    pub path: String,
    pub size_bytes: usize,
    pub header_hex: String,
    pub is_likely_obfuscated: bool,
    pub extracted_strings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WolfPatchEntry {
    pub offset: usize,
    pub new_value: i32,
}

/// Inspects a Wolf RPG Editor `.sav` file: detects header, extracts readable ASCII/UTF-8 labels,
/// and provides safe integer offset scanning & patching (with mandatory auto-backup).
pub fn inspect_wolf_save(path: &Path) -> Result<WolfSaveView, String> {
    let bytes = fs::read(path).map_err(|e| format!("Gagal membaca file Wolf RPG .sav: {e}"))?;
    let hdr_len = bytes.len().min(32);
    let header_hex = bytes[..hdr_len]
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");

    // Extract printable strings (length >= 4) to help user recognize map/character names
    let mut extracted_strings = Vec::new();
    let mut run = Vec::new();
    for &b in &bytes {
        if (0x20..=0x7e).contains(&b) {
            run.push(b);
        } else {
            if run.len() >= 4 {
                if let Ok(s) = String::from_utf8(run.clone()) {
                    let trimmed = s.trim().to_string();
                    if trimmed.len() >= 4 && !extracted_strings.contains(&trimmed) {
                        extracted_strings.push(trimmed);
                        if extracted_strings.len() >= 60 {
                            break;
                        }
                    }
                }
            }
            run.clear();
        }
    }

    // Standard Wolf RPG v2/v3 plain saves typically contain readable ASCII strings or version marker near start
    let is_likely_obfuscated = extracted_strings.is_empty() && bytes.len() > 64;

    Ok(WolfSaveView {
        path: path.to_string_lossy().to_string(),
        size_bytes: bytes.len(),
        header_hex,
        is_likely_obfuscated,
        extracted_strings,
    })
}

/// Scans a Wolf RPG `.sav` file for all 32-bit little-endian integer occurrences matching `target`.
pub fn scan_wolf_int32(path: &Path, target: i32) -> Result<Vec<WolfIntMatch>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Gagal membaca file Wolf RPG .sav: {e}"))?;
    let needle = target.to_le_bytes();
    let mut matches = Vec::new();

    if bytes.len() >= 4 {
        for i in 0..=(bytes.len() - 4) {
            if bytes[i..i + 4] == needle {
                matches.push(WolfIntMatch {
                    offset: i,
                    offset_hex: format!("0x{:06X}", i),
                    value: target,
                });
                if matches.len() >= 250 {
                    break;
                }
            }
        }
    }
    Ok(matches)
}

/// Compares two Wolf RPG `.sav` snapshots (or current vs backup) to pinpoint exact changed Int32 offsets!
#[allow(dead_code)]
pub fn diff_wolf_saves(path_a: &Path, path_b: &Path) -> Result<Vec<(usize, i32, i32)>, String> {
    let a = fs::read(path_a).map_err(|e| e.to_string())?;
    let b = fs::read(path_b).map_err(|e| e.to_string())?;
    let len = a.len().min(b.len());
    let mut diffs = Vec::new();

    let mut i = 0;
    while i + 4 <= len {
        let va = i32::from_le_bytes([a[i], a[i + 1], a[i + 2], a[i + 3]]);
        let vb = i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        if va != vb {
            diffs.push((i, va, vb));
            if diffs.len() >= 200 {
                break;
            }
        }
        i += 4;
    }
    Ok(diffs)
}

pub fn patch_wolf_int32(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    patches: &[WolfPatchEntry],
) -> Result<BackupRecord, String> {
    let mut bytes = fs::read(save_path).map_err(|e| format!("Gagal membaca Wolf RPG .sav: {e}"))?;

    for p in patches {
        if p.offset + 4 > bytes.len() {
            return Err(format!("Offset 0x{:X} di luar ukuran file.", p.offset));
        }
        bytes[p.offset..p.offset + 4].copy_from_slice(&p.new_value.to_le_bytes());
    }

    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        &format!("Auto-backup sebelum edit Wolf RPG ({} offset)", patches.len()),
        "auto",
    )?;

    fs::write(save_path, &bytes).map_err(|e| format!("Gagal menulis Wolf RPG .sav: {e}"))?;
    Ok(backup_rec)
}
