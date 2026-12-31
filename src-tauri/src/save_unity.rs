use crate::paths::PortablePaths;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityPrefEntry {
    pub raw_key: String,
    pub display_key: String,
    pub value_type: String, // "int" | "float" | "string" | "binary"
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityPrefsBundle {
    pub registry_path: String,
    pub entries: Vec<UnityPrefEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityPrefUpdate {
    pub raw_key: String,
    pub value_type: String,
    pub value: String,
}

#[cfg(windows)]
pub fn read_unity_player_prefs(company: &str, product: &str) -> Result<UnityPrefsBundle, String> {
    use winreg::enums::{HKEY_CURRENT_USER, RegType};
    use winreg::RegKey;

    let subkey = format!("Software\\{}\\{}", company.trim(), product.trim());
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(&subkey).map_err(|e| {
        format!("Registry PlayerPrefs tidak ditemukan (HKCU\\{subkey}): {e}")
    })?;

    let mut entries = Vec::new();

    for item in key.enum_values().flatten() {
        let (raw_key, reg_val) = item;
        let display_key = strip_unity_hash_suffix(&raw_key);

        let (value_type, value) = match reg_val.vtype {
            RegType::REG_DWORD => {
                if reg_val.bytes.len() >= 4 {
                    let v = i32::from_le_bytes([
                        reg_val.bytes[0],
                        reg_val.bytes[1],
                        reg_val.bytes[2],
                        reg_val.bytes[3],
                    ]);
                    ("int".to_string(), v.to_string())
                } else {
                    ("int".to_string(), "0".to_string())
                }
            }
            RegType::REG_QWORD => {
                if reg_val.bytes.len() >= 8 {
                    let bits = u64::from_le_bytes([
                        reg_val.bytes[0],
                        reg_val.bytes[1],
                        reg_val.bytes[2],
                        reg_val.bytes[3],
                        reg_val.bytes[4],
                        reg_val.bytes[5],
                        reg_val.bytes[6],
                        reg_val.bytes[7],
                    ]);
                    let f = f64::from_bits(bits);
                    if f.is_finite() {
                        ("float".to_string(), format!("{f}"))
                    } else {
                        ("int".to_string(), (bits as i64).to_string())
                    }
                } else {
                    ("float".to_string(), "0".to_string())
                }
            }
            RegType::REG_BINARY => {
                // Unity stores PlayerPrefs strings as null-terminated UTF-8 REG_BINARY
                let trimmed = reg_val
                    .bytes
                    .strip_suffix(&[0])
                    .unwrap_or(&reg_val.bytes);
                match std::str::from_utf8(trimmed) {
                    Ok(s) => ("string".to_string(), s.to_string()),
                    Err(_) => (
                        "binary".to_string(),
                        reg_val
                            .bytes
                            .iter()
                            .map(|b| format!("{b:02X}"))
                            .collect::<Vec<_>>()
                            .join(" "),
                    ),
                }
            }
            RegType::REG_SZ | RegType::REG_EXPAND_SZ => {
                let s = String::from_utf16_lossy(
                    &reg_val
                        .bytes
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect::<Vec<_>>(),
                );
                ("string".to_string(), s.trim_end_matches('\0').to_string())
            }
            _ => ("binary".to_string(), format!("({} bytes)", reg_val.bytes.len())),
        };

        entries.push(UnityPrefEntry {
            raw_key,
            display_key,
            value_type,
            value,
        });
    }

    entries.sort_by(|a, b| a.display_key.to_lowercase().cmp(&b.display_key.to_lowercase()));

    Ok(UnityPrefsBundle {
        registry_path: format!("HKCU\\{subkey}"),
        entries,
    })
}

#[cfg(windows)]
pub fn write_unity_player_prefs(
    paths: &PortablePaths,
    company: &str,
    product: &str,
    updates: &[UnityPrefUpdate],
) -> Result<String, String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE, RegType};
    use winreg::{RegKey, RegValue};

    // Snapshot current PlayerPrefs to portable JSON backup before modifying Registry
    let snapshot = read_unity_player_prefs(company, product)?;
    let backup_dir = paths.backups_dir.join("unity_playerprefs");
    fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    let safe_name = format!(
        "{}_{}_{}.json",
        Utc::now().format("%Y%m%d_%H%M%S"),
        sanitize_filename(company),
        sanitize_filename(product)
    );
    let backup_file = backup_dir.join(safe_name);
    let backup_json = serde_json::to_string_pretty(&snapshot).map_err(|e| e.to_string())?;
    fs::write(&backup_file, backup_json).map_err(|e| e.to_string())?;

    let subkey = format!("Software\\{}\\{}", company.trim(), product.trim());
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(&subkey, KEY_WRITE)
        .map_err(|e| format!("Gagal membuka Registry untuk tulis (HKCU\\{subkey}): {e}"))?;

    for upd in updates {
        match upd.value_type.as_str() {
            "int" => {
                let parsed: i32 = upd
                    .value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai int tidak valid untuk {}: {}", upd.raw_key, upd.value))?;
                let bytes = parsed.to_le_bytes().to_vec();
                key.set_raw_value(
                    &upd.raw_key,
                    &RegValue {
                        bytes,
                        vtype: RegType::REG_DWORD,
                    },
                )
                .map_err(|e| e.to_string())?;
            }
            "float" => {
                let parsed: f64 = upd
                    .value
                    .trim()
                    .parse()
                    .map_err(|_| format!("Nilai float tidak valid untuk {}: {}", upd.raw_key, upd.value))?;
                let bytes = parsed.to_bits().to_le_bytes().to_vec();
                key.set_raw_value(
                    &upd.raw_key,
                    &RegValue {
                        bytes,
                        vtype: RegType::REG_QWORD,
                    },
                )
                .map_err(|e| e.to_string())?;
            }
            "string" => {
                let mut bytes = upd.value.as_bytes().to_vec();
                bytes.push(0); // Unity REG_BINARY strings are null-terminated UTF-8
                key.set_raw_value(
                    &upd.raw_key,
                    &RegValue {
                        bytes,
                        vtype: RegType::REG_BINARY,
                    },
                )
                .map_err(|e| e.to_string())?;
            }
            _ => {}
        }
    }

    Ok(backup_file.to_string_lossy().to_string())
}

#[cfg(not(windows))]
pub fn read_unity_player_prefs(_company: &str, _product: &str) -> Result<UnityPrefsBundle, String> {
    Err("Unity Registry PlayerPrefs hanya tersedia di Windows.".to_string())
}

#[cfg(not(windows))]
pub fn write_unity_player_prefs(
    _paths: &PortablePaths,
    _company: &str,
    _product: &str,
    _updates: &[UnityPrefUpdate],
) -> Result<String, String> {
    Err("Unity Registry PlayerPrefs hanya tersedia di Windows.".to_string())
}

fn strip_unity_hash_suffix(raw: &str) -> String {
    if let Some(pos) = raw.rfind("_h") {
        let suffix = &raw[pos + 2..];
        if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) {
            return raw[..pos].to_string();
        }
    }
    raw.to_string()
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}
