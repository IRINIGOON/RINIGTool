use crate::save_rgss;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WolfBasicDataEntry {
    pub source: String, // "CDataBase" | "SysDatabase" | "DataBase"
    pub type_index: usize,
    pub type_name: String,
    pub field_name: String,
    pub category: String, // "Currency" | "Stats" | "Other"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WolfBasicDataReport {
    pub install_dir: String,
    pub found_files: Vec<String>,
    pub total_entries: usize,
    pub highlighted_count: usize,
    pub entries: Vec<WolfBasicDataEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssProcessInfo {
    pub pid: u32,
    pub detected: bool,
    pub rgss_version: String, // "RGSS1 (XP)" | "RGSS2 (VX)" | "RGSS3 (VX Ace)" | "Not Detected"
    pub dll_name: Option<String>,
    pub base_address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLocateMatch {
    pub address: String,
    pub current_value: i64,
    pub secondary_address: Option<String>,
    pub secondary_value: Option<i64>,
    pub byte_distance: i64,
    pub encoding: String, // "rgss" | "i32"
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoLocateResponse {
    pub pid: u32,
    pub scanned_mb: f64,
    pub duration_ms: u128,
    pub primary_target: i64,
    pub secondary_target: Option<i64>,
    pub matches: Vec<AutoLocateMatch>,
    pub summary: String,
}

const CURRENCY_KEYS: &[&str] = &[
    "gold", "money", "coin", "yen", "cash", "gil", "zeny", "wallet", "所持金", "お金", "資金", "通貨", "金額",
];

const STAT_KEYS: &[&str] = &[
    "hp", "mp", "sp", "exp", "level", "lv", "atk", "def", "str", "agi", "spd", "mat", "mdf",
    "hit", "luck", "stamina", "energy", "point", "score", "パーティ", "主人公", "戦闘", "体力",
    "気力", "経験値", "攻撃", "防御", "最大", "好感度", "商品",
];

fn classify_label(label: &str) -> &'static str {
    let lower = label.to_lowercase();
    if CURRENCY_KEYS.iter().any(|k| lower.contains(k)) {
        return "Currency";
    }
    if STAT_KEYS.iter().any(|k| lower.contains(k)) {
        return "Stats";
    }
    "Other"
}

/// Parses Wolf RPG Editor `.project` files (length-prefixed null-terminated UTF-8 strings)
/// to extract Database / Variable type names and field labels directly from `Data/BasicData/`.
pub fn parse_wolf_project_strings(bytes: &[u8], source: &str) -> Vec<WolfBasicDataEntry> {
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut strings: Vec<String> = Vec::new();

    // Scan length-prefixed NUL-terminated UTF-8 strings: [u32 len][len-1 utf8 bytes][0x00]
    let mut i = 0;
    while i + 5 <= bytes.len() {
        let len = u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        if (2..=96).contains(&len) && i + 4 + len <= bytes.len() && bytes[i + 4 + len - 1] == 0 {
            let slice = &bytes[i + 4..i + 4 + len - 1];
            if let Ok(s) = std::str::from_utf8(slice) {
                let trimmed = s.trim();
                let valid = !trimmed.is_empty()
                    && trimmed.chars().all(|c| !c.is_control())
                    && trimmed.chars().any(|c| c.is_alphanumeric() || c as u32 >= 0x3000);
                if valid {
                    strings.push(trimmed.to_string());
                    i += 4 + len;
                    continue;
                }
            }
        }
        i += 1;
    }

    let mut cur_type = source.to_string();
    let mut type_idx = 0usize;
    for (idx, s) in strings.into_iter().enumerate() {
        if idx == 0 || (s.len() <= 24 && (s == "system" || s == "システム" || s == "マップ設定")) {
            cur_type = s.clone();
            type_idx += 1;
        }
        let cat = classify_label(&s);
        let key = format!("{source}:{s}");
        if seen.insert(key) {
            entries.push(WolfBasicDataEntry {
                source: source.to_string(),
                type_index: type_idx,
                type_name: cur_type.clone(),
                field_name: s,
                category: cat.to_string(),
            });
        }
    }

    // Sort Currency first, then Stats, then Other BEFORE capping so no Currency/Stats label is dropped!
    entries.sort_by_key(|e| match e.category.as_str() {
        "Currency" => 0,
        "Stats" => 1,
        _ => 2,
    });
    if entries.len() > 1500 {
        entries.truncate(1500);
    }
    entries
}

pub fn wolf_inspect_basicdata(install_dir: &Path) -> Result<WolfBasicDataReport, String> {
    let basic_dir = install_dir.join("Data").join("BasicData");
    if !basic_dir.is_dir() {
        return Err(format!(
            "Folder Data/BasicData tidak ditemukan di {} (jika game memakai arsip Data.wolf terenkripsi, gunakan Live Pair Locator).",
            install_dir.display()
        ));
    }

    let candidates = [
        ("CDataBase", "CDataBase.project"),
        ("SysDatabase", "SysDatabase.project"),
        ("DataBase", "DataBase.project"),
    ];
    let mut found_files = Vec::new();
    let mut all_entries = Vec::new();

    for (label, fname) in candidates {
        let p = basic_dir.join(fname);
        if p.is_file() {
            if let Ok(bytes) = fs::read(&p) {
                found_files.push(fname.to_string());
                all_entries.extend(parse_wolf_project_strings(&bytes, label));
            }
        }
    }

    all_entries.sort_by_key(|e| match e.category.as_str() {
        "Currency" => 0,
        "Stats" => 1,
        _ => 2,
    });
    let highlighted_count = all_entries.iter().filter(|e| e.category != "Other").count();

    Ok(WolfBasicDataReport {
        install_dir: install_dir.to_string_lossy().to_string(),
        found_files,
        total_entries: all_entries.len(),
        highlighted_count,
        entries: all_entries,
    })
}

/// Pure algorithm for finding paired values in a raw memory buffer (tested independently of Win32).
fn find_paired_i32_in_chunk(
    buf: &[u8],
    base_addr: usize,
    primary_bytes: [u8; 4],
    secondary_bytes: Option<[u8; 4]>,
    max_distance: usize,
    encoding: &str,
    primary_val: i64,
    secondary_val: Option<i64>,
    out: &mut Vec<AutoLocateMatch>,
    limit: usize,
) {
    if buf.len() < 4 {
        return;
    }
    let mut i = 0;
    while i + 4 <= buf.len() {
        if buf[i..i + 4] == primary_bytes {
            let addr = base_addr + i;
            if let Some(sec_b) = secondary_bytes {
                let start = i.saturating_sub(max_distance);
                let end = (i + max_distance).min(buf.len() - 4);
                let mut best: Option<(usize, i64)> = None;
                let mut j = start;
                while j <= end {
                    if j != i && buf[j..j + 4] == sec_b {
                        let dist = (j as i64) - (i as i64);
                        if best.map(|(_, bd)| dist.abs() < bd.abs()).unwrap_or(true) {
                            best = Some((base_addr + j, dist));
                        }
                    }
                    j += 4;
                }
                if let Some((sec_addr, dist)) = best {
                    out.push(AutoLocateMatch {
                        address: format!("0x{:X}", addr),
                        current_value: primary_val,
                        secondary_address: Some(format!("0x{:X}", sec_addr)),
                        secondary_value: secondary_val,
                        byte_distance: dist,
                        encoding: encoding.to_string(),
                        note: format!("Pasangan ditemukan ({:+} byte)", dist),
                    });
                    if out.len() >= limit {
                        return;
                    }
                }
            } else {
                out.push(AutoLocateMatch {
                    address: format!("0x{:X}", addr),
                    current_value: primary_val,
                    secondary_address: None,
                    secondary_value: None,
                    byte_distance: 0,
                    encoding: encoding.to_string(),
                    note: "Match tunggal".to_string(),
                });
                if out.len() >= limit {
                    return;
                }
            }
        }
        i += 4;
    }
}

#[cfg(windows)]
mod win_live {
    use super::*;
    use std::mem::{size_of, zeroed};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
        TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
    };
    use windows_sys::Win32::System::Memory::{
        VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READWRITE,
        PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
        PROCESS_VM_WRITE,
    };

    pub fn inspect_rgss_process(pid: u32) -> Result<RgssProcessInfo, String> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return Err(format!("Gagal membaca modul proses PID {pid} (pastikan game berjalan)."));
            }
            let mut me: MODULEENTRY32W = zeroed();
            me.dwSize = size_of::<MODULEENTRY32W>() as u32;
            let mut ok = Module32FirstW(snap, &mut me);
            while ok != 0 {
                let len = me.szModule.iter().position(|&c| c == 0).unwrap_or(me.szModule.len());
                let name = String::from_utf16_lossy(&me.szModule[..len]);
                let lower = name.to_lowercase();
                if lower.starts_with("rgss") && lower.ends_with(".dll") {
                    let ver = if lower.starts_with("rgss3") {
                        "RGSS3 (RPG Maker VX Ace)"
                    } else if lower.starts_with("rgss2") {
                        "RGSS2 (RPG Maker VX)"
                    } else {
                        "RGSS1 (RPG Maker XP)"
                    };
                    let base = format!("0x{:X}", me.modBaseAddr as usize);
                    CloseHandle(snap);
                    return Ok(RgssProcessInfo {
                        pid,
                        detected: true,
                        rgss_version: ver.to_string(),
                        dll_name: Some(name),
                        base_address: Some(base),
                    });
                }
                ok = Module32NextW(snap, &mut me);
            }
            CloseHandle(snap);
        }
        Ok(RgssProcessInfo {
            pid,
            detected: false,
            rgss_version: "Tidak terdeteksi RGSS*.dll".to_string(),
            dll_name: None,
            base_address: None,
        })
    }

    pub fn scan_paired_memory(
        pid: u32,
        primary_val: i64,
        secondary_val: Option<i64>,
        max_distance: usize,
        is_rgss: bool,
    ) -> Result<AutoLocateResponse, String> {
        let start_t = Instant::now();
        let primary_enc: i32 = if is_rgss {
            ((primary_val as i32).wrapping_shl(1)) | 1
        } else {
            primary_val as i32
        };
        let secondary_enc: Option<i32> = secondary_val.map(|v| {
            if is_rgss {
                ((v as i32).wrapping_shl(1)) | 1
            } else {
                v as i32
            }
        });

        let encoding = if is_rgss { "rgss" } else { "i32" };
        let primary_bytes = primary_enc.to_le_bytes();
        let secondary_bytes = secondary_enc.map(|v| v.to_le_bytes());

        let mut matches = Vec::new();
        let mut scanned_bytes: usize = 0;

        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
            if handle.is_null() {
                return Err(format!("Gagal membuka proses PID {pid}. Jalankan game atau coba Run as Administrator."));
            }

            let mut addr: usize = 0x10000;
            let max_addr: usize = 0x7FFF_FFFF_0000;
            let mut mbi: MEMORY_BASIC_INFORMATION = zeroed();
            let mut buf = Vec::with_capacity(1024 * 1024);

            while addr < max_addr && matches.len() < 80 {
                let res = VirtualQueryEx(
                    handle,
                    addr as *const _,
                    &mut mbi,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                );
                if res == 0 {
                    break;
                }
                let region_base = mbi.BaseAddress as usize;
                let region_size = mbi.RegionSize;
                let next = region_base.saturating_add(region_size);

                let writable = mbi.State == MEM_COMMIT
                    && (mbi.Protect & PAGE_GUARD) == 0
                    && (mbi.Protect & PAGE_NOACCESS) == 0
                    && ((mbi.Protect & PAGE_READWRITE) != 0
                        || (mbi.Protect & PAGE_EXECUTE_READWRITE) != 0)
                    && region_size <= 64 * 1024 * 1024;

                if writable && region_size >= 16 {
                    buf.resize(region_size, 0);
                    let mut read_len: usize = 0;
                    if ReadProcessMemory(
                        handle,
                        region_base as *const _,
                        buf.as_mut_ptr() as *mut _,
                        region_size,
                        &mut read_len,
                    ) != 0
                        && read_len >= 4
                    {
                        scanned_bytes += read_len;
                        find_paired_i32_in_chunk(
                            &buf[..read_len],
                            region_base,
                            primary_bytes,
                            secondary_bytes,
                            max_distance.clamp(16, 4096),
                            encoding,
                            primary_val,
                            secondary_val,
                            &mut matches,
                            80,
                        );
                    }
                }

                if next <= addr {
                    break;
                }
                addr = next;
            }
            CloseHandle(handle);
        }

        // Prefer tightest byte distance first (e.g. @gold & @steps inside same Game_Party object!)
        matches.sort_by_key(|m| m.byte_distance.abs());

        let duration_ms = start_t.elapsed().as_millis();
        let scanned_mb = (scanned_bytes as f64) / (1024.0 * 1024.0);
        let summary = if matches.is_empty() {
            "Belum ditemukan pasangan alamat. Pastikan angka sesuai nilai saat ini di dalam game (coba perbesar jarak byte).".to_string()
        } else {
            format!(
                "Ditemukan {} kandidat live ({:.1} MB dipindai dalam {} ms) — siap langsung edit tanpa UMS!",
                matches.len(),
                scanned_mb,
                duration_ms
            )
        };

        Ok(AutoLocateResponse {
            pid,
            scanned_mb,
            duration_ms,
            primary_target: primary_val,
            secondary_target: secondary_val,
            matches,
            summary,
        })
    }

    pub fn write_live_value(
        pid: u32,
        address_hex: &str,
        new_value: i64,
        is_rgss: bool,
    ) -> Result<(), String> {
        let cleaned = address_hex
            .trim()
            .trim_start_matches("0x")
            .trim_start_matches("0X");
        let addr = usize::from_str_radix(cleaned, 16)
            .map_err(|_| format!("Alamat hex tidak valid: {address_hex}"))?;

        let enc: i32 = if is_rgss {
            ((new_value as i32).wrapping_shl(1)) | 1
        } else {
            new_value as i32
        };
        let bytes = enc.to_le_bytes();

        unsafe {
            let handle = OpenProcess(PROCESS_VM_WRITE | PROCESS_VM_OPERATION, 0, pid);
            if handle.is_null() {
                return Err(format!("Gagal membuka izin tulis ke PID {pid}."));
            }
            let mut written: usize = 0;
            let ok = WriteProcessMemory(
                handle,
                addr as *mut _,
                bytes.as_ptr() as *const _,
                bytes.len(),
                &mut written,
            );
            CloseHandle(handle);
            if ok == 0 || written != bytes.len() {
                return Err("Gagal menulis nilai ke memori target.".to_string());
            }
        }
        Ok(())
    }
}

pub fn rgss_inspect_process(pid: u32) -> Result<RgssProcessInfo, String> {
    #[cfg(windows)]
    {
        win_live::inspect_rgss_process(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err("Hanya didukung di Windows.".to_string())
    }
}

pub fn rgss_auto_locate_live(
    pid: u32,
    gold: Option<i64>,
    secondary_val: Option<i64>,
    save_path: Option<String>,
    max_distance: Option<usize>,
) -> Result<AutoLocateResponse, String> {
    // If user didn't type Gold manually, try extracting Gold + a non-zero variable automatically from latest RGSS save!
    let mut target_primary = gold;
    let mut target_secondary = secondary_val;

    if target_primary.is_none() {
        if let Some(sp) = save_path {
            let view = save_rgss::load_rgss_save(Path::new(&sp))?;
            target_primary = Some(view.gold);
            if target_secondary.is_none() {
                if view.steps > 0 && view.steps != view.gold {
                    target_secondary = Some(view.steps);
                } else if let Some(v) = view
                    .variables
                    .iter()
                    .find(|v| v.value != 0 && Some(v.value) != target_primary)
                {
                    target_secondary = Some(v.value);
                }
            }
        }
    }

    let primary = target_primary.ok_or(
        "Masukkan angka Gold saat ini (atau pilih file save .rvdata2/.rvdata/.rxdata agar otomatis terbaca).",
    )?;

    #[cfg(windows)]
    {
        win_live::scan_paired_memory(pid, primary, target_secondary, max_distance.unwrap_or(256), true)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, primary, target_secondary, max_distance);
        Err("Hanya didukung di Windows.".to_string())
    }
}

pub fn wolf_auto_locate_live(
    pid: u32,
    primary_val: i64,
    secondary_val: Option<i64>,
    max_distance: Option<usize>,
) -> Result<AutoLocateResponse, String> {
    #[cfg(windows)]
    {
        win_live::scan_paired_memory(
            pid,
            primary_val,
            secondary_val,
            max_distance.unwrap_or(1024),
            false,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, primary_val, secondary_val, max_distance);
        Err("Hanya didukung di Windows.".to_string())
    }
}

pub fn classic_live_write(
    pid: u32,
    address_hex: &str,
    new_value: i64,
    encoding: &str,
) -> Result<(), String> {
    let is_rgss = encoding.eq_ignore_ascii_case("rgss");
    #[cfg(windows)]
    {
        win_live::write_live_value(pid, address_hex, new_value, is_rgss)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, address_hex, new_value, is_rgss);
        Err("Hanya didukung di Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wolf_project_utf8_labels_and_highlights_currency_stats() {
        let mut blob = Vec::new();
        for s in ["system", "所持金", "HP名称", "戦闘回数", "マップ名"] {
            let b = s.as_bytes();
            let len = (b.len() + 1) as u32;
            blob.extend_from_slice(&len.to_le_bytes());
            blob.extend_from_slice(b);
            blob.push(0);
        }
        let entries = parse_wolf_project_strings(&blob, "CDataBase");
        assert!(entries.iter().any(|e| e.field_name == "所持金" && e.category == "Currency"));
        assert!(entries.iter().any(|e| e.field_name == "HP名称" && e.category == "Stats"));
        assert_eq!(entries[0].category, "Currency");
    }

    #[test]
    fn paired_rgss_and_wolf_memory_locator_finds_exact_offset() {
        // Synthetic RGSS heap: @gold=1250 -> (1250<<1)|1 = 2501, @steps=42 -> 85, separated by 12 bytes
        let mut mem = vec![0u8; 128];
        mem[16..20].copy_from_slice(&(((1250i32) << 1) | 1).to_le_bytes());
        mem[28..32].copy_from_slice(&(((42i32) << 1) | 1).to_le_bytes());

        let mut out = Vec::new();
        find_paired_i32_in_chunk(
            &mem,
            0x2000_0000,
            (((1250i32) << 1) | 1).to_le_bytes(),
            Some((((42i32) << 1) | 1).to_le_bytes()),
            64,
            "rgss",
            1250,
            Some(42),
            &mut out,
            10,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].address, "0x20000010");
        assert_eq!(out[0].byte_distance, 12);
    }
}
