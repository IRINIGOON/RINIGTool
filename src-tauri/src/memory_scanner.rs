use crate::paths::PortablePaths;
use crate::pointer_scanner::{self, PointerChainResult};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub memory_mb: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    I32,
    I64,
    F32,
    F64,
    U8,
    Rgss,
    XorI32,
    Utf8,
    Utf16,
    Aob,
}

impl ValueType {
    pub fn is_variable_len(&self) -> bool {
        matches!(self, ValueType::Utf8 | ValueType::Utf16 | ValueType::Aob)
    }

    pub fn byte_size(&self) -> usize {
        match self {
            ValueType::U8 | ValueType::Utf8 | ValueType::Aob => 1,
            ValueType::Utf16 => 2,
            ValueType::I32 | ValueType::F32 | ValueType::Rgss => 4,
            ValueType::I64 | ValueType::F64 | ValueType::XorI32 => 8,
        }
    }

    pub fn align(&self) -> usize {
        match self {
            ValueType::U8 | ValueType::Utf8 | ValueType::Aob => 1,
            ValueType::Utf16 => 2,
            ValueType::I32
            | ValueType::F32
            | ValueType::I64
            | ValueType::F64
            | ValueType::Rgss
            | ValueType::XorI32 => 4,
        }
    }

    pub fn watch_read_len(&self, hint: &str) -> usize {
        match self {
            ValueType::Utf8 => hint.len().clamp(16, 128),
            ValueType::Utf16 => (hint.encode_utf16().count() * 2).clamp(32, 256),
            ValueType::Aob => parse_aob_concrete(hint)
                .map(|b| b.len().clamp(1, 64))
                .unwrap_or(8),
            _ => self.byte_size(),
        }
    }

    pub fn parse_to_bytes(&self, input: &str) -> Result<Vec<u8>, String> {
        let s = input.trim();
        match self {
            ValueType::U8 => s
                .parse::<u8>()
                .map(|v| vec![v])
                .map_err(|_| format!("Nilai u8 tidak valid: {s}")),
            ValueType::I32 => s
                .parse::<i32>()
                .map(|v| v.to_le_bytes().to_vec())
                .map_err(|_| format!("Nilai i32 tidak valid: {s}")),
            ValueType::I64 => s
                .parse::<i64>()
                .map(|v| v.to_le_bytes().to_vec())
                .map_err(|_| format!("Nilai i64 tidak valid: {s}")),
            ValueType::F32 => s
                .parse::<f32>()
                .map(|v| v.to_le_bytes().to_vec())
                .map_err(|_| format!("Nilai f32 tidak valid: {s}")),
            ValueType::F64 => s
                .parse::<f64>()
                .map(|v| v.to_le_bytes().to_vec())
                .map_err(|_| format!("Nilai f64 tidak valid: {s}")),
            ValueType::Rgss => {
                let v = s
                    .parse::<i32>()
                    .map_err(|_| format!("Nilai RGSS Fixnum tidak valid: {s}"))?;
                // Ruby 32-bit Fixnum range: -(2^30) .. (2^30 - 1)
                if !(-1_073_741_824..=1_073_741_823).contains(&v) {
                    return Err(format!("Nilai RGSS di luar batas Fixnum 31-bit: {s}"));
                }
                let encoded = v.wrapping_shl(1) | 1;
                Ok(encoded.to_le_bytes().to_vec())
            }
            ValueType::XorI32 => s
                .parse::<i32>()
                .map(|v| v.to_le_bytes().to_vec())
                .map_err(|_| format!("Nilai XOR Int32 tidak valid: {s}")),
            ValueType::Utf8 => {
                if input.is_empty() {
                    return Err("Teks UTF-8 tidak boleh kosong.".to_string());
                }
                Ok(input.as_bytes().to_vec())
            }
            ValueType::Utf16 => {
                if input.is_empty() {
                    return Err("Teks UTF-16 tidak boleh kosong.".to_string());
                }
                let mut out = Vec::with_capacity(input.len() * 2);
                for u in input.encode_utf16() {
                    out.extend_from_slice(&u.to_le_bytes());
                }
                Ok(out)
            }
            ValueType::Aob => parse_aob_concrete(s),
        }
    }

    pub fn format_bytes(&self, bytes: &[u8]) -> String {
        match self {
            ValueType::U8 if !bytes.is_empty() => bytes[0].to_string(),
            ValueType::I32 if bytes.len() >= 4 => {
                i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string()
            }
            ValueType::Rgss if bytes.len() >= 4 => {
                let raw = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if (raw & 1) == 1 {
                    (raw >> 1).to_string()
                } else {
                    format!("!{raw}")
                }
            }
            ValueType::XorI32 if bytes.len() >= 8 => {
                let key = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                let hidden = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                (hidden ^ key).to_string()
            }
            ValueType::I64 if bytes.len() >= 8 => i64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ])
            .to_string(),
            ValueType::F32 if bytes.len() >= 4 => {
                let v = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                format!("{v:.3}")
            }
            ValueType::F64 if bytes.len() >= 8 => {
                let v = f64::from_le_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ]);
                format!("{v:.3}")
            }
            ValueType::Utf8 => {
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                String::from_utf8_lossy(&bytes[..end]).to_string()
            }
            ValueType::Utf16 => {
                let mut units = Vec::with_capacity(bytes.len() / 2);
                for chunk in bytes.chunks_exact(2) {
                    let u = u16::from_le_bytes([chunk[0], chunk[1]]);
                    if u == 0 {
                        break;
                    }
                    units.push(u);
                }
                String::from_utf16_lossy(&units)
            }
            ValueType::Aob => bytes
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
            _ => "?".to_string(),
        }
    }

    fn compare_bytes(
        &self,
        curr: &[u8],
        prev: &[u8],
        mode: ScanMode,
        target: Option<&[u8]>,
        target_max: Option<&[u8]>,
    ) -> bool {
        match self {
            ValueType::U8 => {
                let c = curr[0];
                let p = prev[0];
                let t = target.map(|b| b[0]);
                let tmax = target_max.map(|b| b[0]);
                cmp_ord(c, p, t, tmax, mode)
            }
            ValueType::I32 => {
                let c = i32::from_le_bytes([curr[0], curr[1], curr[2], curr[3]]);
                let p = i32::from_le_bytes([prev[0], prev[1], prev[2], prev[3]]);
                let t = target.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                let tmax = target_max.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                cmp_ord(c, p, t, tmax, mode)
            }
            ValueType::Rgss => {
                let c_raw = i32::from_le_bytes([curr[0], curr[1], curr[2], curr[3]]);
                let p_raw = i32::from_le_bytes([prev[0], prev[1], prev[2], prev[3]]);
                // Ruby Fixnum MUST have LSB == 1; skip even values (object pointers) to eliminate noise
                if (c_raw & 1) == 0 || (p_raw & 1) == 0 {
                    return false;
                }
                let c = c_raw >> 1;
                let p = p_raw >> 1;
                let t = target.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 1);
                let tmax = target_max.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 1);
                cmp_ord(c, p, t, tmax, mode)
            }
            ValueType::XorI32 => {
                let ck = i32::from_le_bytes([curr[0], curr[1], curr[2], curr[3]]);
                let ch = i32::from_le_bytes([curr[4], curr[5], curr[6], curr[7]]);
                let pk = i32::from_le_bytes([prev[0], prev[1], prev[2], prev[3]]);
                let ph = i32::from_le_bytes([prev[4], prev[5], prev[6], prev[7]]);
                // Require non-zero crypto key so plain unencrypted integers adjacent to 0 don't spam results
                if ck == 0 || pk == 0 || ck == -1 || pk == -1 {
                    return false;
                }
                let c = ch ^ ck;
                let p = ph ^ pk;
                let t = target.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                let tmax = target_max.map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                cmp_ord(c, p, t, tmax, mode)
            }
            ValueType::I64 => {
                let c = i64::from_le_bytes([
                    curr[0], curr[1], curr[2], curr[3], curr[4], curr[5], curr[6], curr[7],
                ]);
                let p = i64::from_le_bytes([
                    prev[0], prev[1], prev[2], prev[3], prev[4], prev[5], prev[6], prev[7],
                ]);
                let t = target.map(|b| {
                    i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                });
                let tmax = target_max.map(|b| {
                    i64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                });
                cmp_ord(c, p, t, tmax, mode)
            }
            ValueType::F32 => {
                let c = f32::from_le_bytes([curr[0], curr[1], curr[2], curr[3]]);
                let p = f32::from_le_bytes([prev[0], prev[1], prev[2], prev[3]]);
                if !c.is_finite() {
                    return false;
                }
                let t = target.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64);
                let tmax =
                    target_max.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64);
                cmp_float(c as f64, p as f64, t, tmax, mode, 0.01)
            }
            ValueType::F64 => {
                let c = f64::from_le_bytes([
                    curr[0], curr[1], curr[2], curr[3], curr[4], curr[5], curr[6], curr[7],
                ]);
                let p = f64::from_le_bytes([
                    prev[0], prev[1], prev[2], prev[3], prev[4], prev[5], prev[6], prev[7],
                ]);
                if !c.is_finite() {
                    return false;
                }
                let t = target.map(|b| {
                    f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                });
                let tmax = target_max.map(|b| {
                    f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                });
                cmp_float(c, p, t, tmax, mode, 0.001)
            }
            ValueType::Utf8 | ValueType::Utf16 | ValueType::Aob => match mode {
                ScanMode::Exact => target.map(|t| curr == t).unwrap_or(false),
                ScanMode::Changed => curr != prev,
                ScanMode::Unchanged => curr == prev,
                _ => false,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Exact,
    Increased,
    Decreased,
    Changed,
    Unchanged,
    GreaterThan,
    LessThan,
    Between,
    UnknownInitial,
}

fn cmp_ord<T: Ord>(
    curr: T,
    prev: T,
    target: Option<T>,
    target_max: Option<T>,
    mode: ScanMode,
) -> bool {
    match mode {
        ScanMode::Exact => target.map(|t| curr == t).unwrap_or(false),
        ScanMode::Increased => curr > prev,
        ScanMode::Decreased => curr < prev,
        ScanMode::Changed => curr != prev,
        ScanMode::Unchanged => curr == prev,
        ScanMode::GreaterThan => target.map(|t| curr > t).unwrap_or(false),
        ScanMode::LessThan => target.map(|t| curr < t).unwrap_or(false),
        ScanMode::Between => match (target, target_max) {
            (Some(lo), Some(hi)) => curr >= lo && curr <= hi,
            _ => false,
        },
        ScanMode::UnknownInitial => true,
    }
}

fn cmp_float(
    curr: f64,
    prev: f64,
    target: Option<f64>,
    target_max: Option<f64>,
    mode: ScanMode,
    eps: f64,
) -> bool {
    match mode {
        ScanMode::Exact => target.map(|t| (curr - t).abs() <= eps).unwrap_or(false),
        ScanMode::Increased => curr > prev + eps,
        ScanMode::Decreased => curr < prev - eps,
        ScanMode::Changed => (curr - prev).abs() > eps,
        ScanMode::Unchanged => (curr - prev).abs() <= eps,
        ScanMode::GreaterThan => target.map(|t| curr > t).unwrap_or(false),
        ScanMode::LessThan => target.map(|t| curr < t).unwrap_or(false),
        ScanMode::Between => match (target, target_max) {
            (Some(lo), Some(hi)) => curr >= lo - eps && curr <= hi + eps,
            _ => false,
        },
        ScanMode::UnknownInitial => true,
    }
}

pub fn parse_aob_pattern(input: &str) -> Result<Vec<Option<u8>>, String> {
    let mut pat = Vec::new();
    let mut concrete = 0usize;
    for tok in input.split_whitespace() {
        if tok == "?" || tok == "??" || tok == "*" || tok == "**" {
            pat.push(None);
        } else {
            let clean = tok.trim_start_matches("0x").trim_start_matches("0X");
            if clean.len() != 2 {
                return Err(format!("Byte hex AoB tidak valid: '{tok}' (contoh: 48 8B ?? 00)"));
            }
            let b = u8::from_str_radix(clean, 16)
                .map_err(|_| format!("Byte hex AoB tidak valid: '{tok}'"))?;
            pat.push(Some(b));
            concrete += 1;
        }
    }
    if pat.is_empty() || concrete == 0 {
        return Err("Pola AoB harus memiliki minimal 1 byte hex nyata (contoh: 48 8B ?? 00).".to_string());
    }
    Ok(pat)
}

fn parse_aob_concrete(input: &str) -> Result<Vec<u8>, String> {
    let pat = parse_aob_pattern(input)?;
    let mut out = Vec::with_capacity(pat.len());
    for p in pat {
        match p {
            Some(b) => out.push(b),
            None => {
                return Err(
                    "Penulisan AoB tidak boleh memakai wildcard '??' — isi semua byte hex."
                        .to_string(),
                )
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
struct RawMatch {
    address: u64,
    last_bytes: Vec<u8>,
}

struct UnknownSnapshot {
    regions: Vec<(u64, Vec<u8>)>,
    total_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResultItem {
    pub address: String,
    pub value: String,
    pub previous_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResponse {
    pub total_matches: usize,
    pub truncated: bool,
    pub value_type: ValueType,
    pub items: Vec<ScanResultItem>,
    pub is_unknown_snapshot: bool,
    pub snapshot_mb: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchEntry {
    pub id: String,
    pub label: String,
    pub address: String,
    pub value_type: ValueType,
    pub current_value: String,
    pub frozen: bool,
    pub freeze_value: String,
    #[serde(default)]
    pub pointer_module: Option<String>,
    #[serde(default)]
    pub pointer_base_offset: Option<u64>,
    #[serde(default)]
    pub pointer_offsets: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub pause_key: String,
    pub slow_key: String,
    pub freeze_key: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            pause_key: "F6".to_string(),
            slow_key: "F7".to_string(),
            freeze_key: "F8".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheatTableFile {
    pub name: String,
    pub process_name: String,
    pub updated_at: String,
    pub entries: Vec<WatchEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryScannerStateSnapshot {
    pub attached_pid: Option<u32>,
    pub attached_name: Option<String>,
    pub value_type: ValueType,
    pub watchlist: Vec<WatchEntry>,
    pub scan_response: Option<ScanResponse>,
    pub can_undo_write: bool,
    pub speed_rate: f64,
    pub hotkeys: HotkeyConfig,
    pub pointer_results: Vec<PointerChainResult>,
}

#[derive(Debug, Clone)]
struct WriteUndoBatch {
    pid: u32,
    entries: Vec<(u64, Vec<u8>)>,
    description: String,
}

pub struct ScannerInner {
    pub attached_pid: Option<u32>,
    pub attached_name: Option<String>,
    pub value_type: ValueType,
    matches: Vec<RawMatch>,
    unknown_snapshot: Option<UnknownSnapshot>,
    pub watchlist: Vec<WatchEntry>,
    last_write_undo: Option<WriteUndoBatch>,
    speed_rate: f64, // 0.0 = Paused, 0.25/0.5/0.75 = Slow-Mo, 1.0 = Normal
    suspended_pid: Option<u32>,
    hotkeys: HotkeyConfig,
    pointer_results: Vec<PointerChainResult>,
}

impl Drop for ScannerInner {
    fn drop(&mut self) {
        if let Some(pid) = self.suspended_pid.take() {
            let _ = resume_process(pid);
        }
    }
}

#[derive(Clone)]
pub struct MemoryScanner {
    inner: Arc<Mutex<ScannerInner>>,
}

impl MemoryScanner {
    pub fn new() -> Self {
        let inner = Arc::new(Mutex::new(ScannerInner {
            attached_pid: None,
            attached_name: None,
            value_type: ValueType::I32,
            matches: Vec::new(),
            unknown_snapshot: None,
            watchlist: Vec::new(),
            last_write_undo: None,
            speed_rate: 1.0,
            suspended_pid: None,
            hotkeys: HotkeyConfig::default(),
            pointer_results: Vec::new(),
        }));

        // Thread 1: Lightweight value freezer (supports both direct addresses & permanent pointer chains)
        let freezer_inner = Arc::clone(&inner);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(160));
            let (pid_opt, frozen_entries): (Option<u32>, Vec<WatchEntry>) = {
                let guard = match freezer_inner.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                let Some(pid) = guard.attached_pid else {
                    continue;
                };
                let list = guard
                    .watchlist
                    .iter()
                    .filter(|w| w.frozen)
                    .cloned()
                    .collect();
                (Some(pid), list)
            };

            if let Some(pid) = pid_opt {
                if !frozen_entries.is_empty() {
                    let has_ptr = frozen_entries.iter().any(|w| w.pointer_module.is_some());
                    let modules = if has_ptr {
                        pointer_scanner::list_process_modules(pid).unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    let ptr_size = if has_ptr {
                        pointer_scanner::detect_pointer_size(pid)
                    } else {
                        8
                    };

                    let jobs: Vec<(u64, Vec<u8>)> = frozen_entries
                        .iter()
                        .filter_map(|w| {
                            let addr = resolve_watch_address(pid, &modules, ptr_size, w)?;
                            prepare_write_job(pid, addr, w.value_type, &w.freeze_value).ok()
                        })
                        .collect();
                    if !jobs.is_empty() {
                        let _ = write_process_batch(pid, &jobs);
                    }
                }
            }
        });

        // Thread 3: Global In-Game Hotkeys (edge-triggered GetAsyncKeyState, zero overhead when OFF)
        let hk_inner = Arc::clone(&inner);
        thread::spawn(move || {
            let mut prev_pause = false;
            let mut prev_slow = false;
            let mut prev_freeze = false;
            loop {
                let (enabled, pid_opt, pause_vk, slow_vk, freeze_vk) = {
                    let guard = match hk_inner.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    (
                        guard.hotkeys.enabled,
                        guard.attached_pid,
                        vk_from_key_name(&guard.hotkeys.pause_key),
                        vk_from_key_name(&guard.hotkeys.slow_key),
                        vk_from_key_name(&guard.hotkeys.freeze_key),
                    )
                };

                if !enabled || pid_opt.is_none() {
                    prev_pause = false;
                    prev_slow = false;
                    prev_freeze = false;
                    thread::sleep(Duration::from_millis(200));
                    continue;
                }

                let pid = pid_opt.unwrap();
                let cur_pause = pause_vk.map(is_vk_down).unwrap_or(false);
                let cur_slow = slow_vk.map(is_vk_down).unwrap_or(false);
                let cur_freeze = freeze_vk.map(is_vk_down).unwrap_or(false);

                if cur_pause && !prev_pause {
                    let mut guard = hk_inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.attached_pid == Some(pid) {
                        if guard.speed_rate <= 0.01 {
                            guard.speed_rate = 1.0;
                            if let Some(sp) = guard.suspended_pid.take() {
                                let _ = resume_process(sp);
                            }
                            let _ = resume_process(pid);
                        } else if suspend_process(pid).is_ok() {
                            guard.suspended_pid = Some(pid);
                            guard.speed_rate = 0.0;
                        }
                    }
                }

                if cur_slow && !prev_slow {
                    let mut guard = hk_inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.attached_pid == Some(pid) {
                        if guard.speed_rate > 0.01 && guard.speed_rate < 0.95 {
                            guard.speed_rate = 1.0;
                            if let Some(sp) = guard.suspended_pid.take() {
                                let _ = resume_process(sp);
                            }
                            let _ = resume_process(pid);
                        } else {
                            if let Some(sp) = guard.suspended_pid.take() {
                                let _ = resume_process(sp);
                            }
                            guard.speed_rate = 0.5;
                        }
                    }
                }

                if cur_freeze && !prev_freeze {
                    let mut guard = hk_inner.lock().unwrap_or_else(|e| e.into_inner());
                    if !guard.watchlist.is_empty() {
                        let any_unfrozen = guard.watchlist.iter().any(|w| !w.frozen);
                        for w in &mut guard.watchlist {
                            w.frozen = any_unfrozen;
                            if w.freeze_value.is_empty() {
                                w.freeze_value = w.current_value.clone();
                            }
                        }
                    }
                }

                prev_pause = cur_pause;
                prev_slow = cur_slow;
                prev_freeze = cur_freeze;
                thread::sleep(Duration::from_millis(55));
            }
        });

        // Thread 2: Universal Win32 Process Pause & Slow-Motion Controller (zero-DLL, AV-safe)
        let speed_inner = Arc::clone(&inner);
        thread::spawn(move || loop {
            let (pid_opt, rate, prev_susp) = {
                let guard = match speed_inner.lock() {
                    Ok(g) => g,
                    Err(p) => p.into_inner(),
                };
                (guard.attached_pid, guard.speed_rate, guard.suspended_pid)
            };

            // If detached or process changed, make sure any previously suspended PID is resumed
            if let Some(old_pid) = prev_susp {
                if pid_opt != Some(old_pid) || rate >= 0.99 {
                    let _ = resume_process(old_pid);
                    if let Ok(mut g) = speed_inner.lock() {
                        if g.suspended_pid == Some(old_pid) {
                            g.suspended_pid = None;
                        }
                    }
                }
            }

            let Some(pid) = pid_opt else {
                thread::sleep(Duration::from_millis(120));
                continue;
            };

            if rate >= 0.99 {
                thread::sleep(Duration::from_millis(100));
            } else if rate <= 0.01 {
                // Full Pause (0x)
                if prev_susp != Some(pid) {
                    if suspend_process(pid).is_ok() {
                        if let Ok(mut g) = speed_inner.lock() {
                            g.suspended_pid = Some(pid);
                        }
                    }
                }
                thread::sleep(Duration::from_millis(80));
            } else {
                // Smooth PWM Slow-Motion (0.25x, 0.5x, 0.75x) over 32ms window
                let period_ms = 32.0;
                let run_ms = (period_ms * rate).round().clamp(4.0, 28.0) as u64;
                let pause_ms = (32u64).saturating_sub(run_ms).max(4);

                if prev_susp == Some(pid) {
                    let _ = resume_process(pid);
                    if let Ok(mut g) = speed_inner.lock() {
                        g.suspended_pid = None;
                    }
                }
                thread::sleep(Duration::from_millis(run_ms));

                // Re-check rate before suspending
                let still_slow = speed_inner
                    .lock()
                    .map(|g| g.attached_pid == Some(pid) && g.speed_rate > 0.01 && g.speed_rate < 0.99)
                    .unwrap_or(false);
                if still_slow {
                    if suspend_process(pid).is_ok() {
                        if let Ok(mut g) = speed_inner.lock() {
                            g.suspended_pid = Some(pid);
                        }
                    }
                    thread::sleep(Duration::from_millis(pause_ms));
                }
            }
        });

        Self { inner }
    }

    pub fn ensure_resumed(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.speed_rate = 1.0;
        if let Some(pid) = guard.suspended_pid.take() {
            let _ = resume_process(pid);
        }
    }

    pub fn set_speed_rate(&self, rate: f64) -> Result<f64, String> {
        let clamped = if rate <= 0.01 {
            0.0
        } else if rate >= 0.95 {
            1.0
        } else {
            rate.clamp(0.1, 0.9)
        };

        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        let pid = guard
            .attached_pid
            .ok_or("Belum attach ke proses game mana pun.")?;

        if clamped >= 0.99 {
            guard.speed_rate = 1.0;
            if let Some(spid) = guard.suspended_pid.take() {
                let _ = resume_process(spid);
            }
            let _ = resume_process(pid);
        } else if clamped <= 0.01 {
            suspend_process(pid)?;
            guard.suspended_pid = Some(pid);
            guard.speed_rate = 0.0;
        } else {
            // Verify suspend/resume works immediately
            suspend_process(pid)?;
            let _ = resume_process(pid);
            guard.suspended_pid = None;
            guard.speed_rate = clamped;
        }
        Ok(guard.speed_rate)
    }

    pub fn get_state_snapshot(&self) -> Result<MemoryScannerStateSnapshot, String> {
        let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        let scan_response = if guard.unknown_snapshot.is_some() || !guard.matches.is_empty() {
            Some(build_scan_response(&guard))
        } else {
            None
        };
        Ok(MemoryScannerStateSnapshot {
            attached_pid: guard.attached_pid,
            attached_name: guard.attached_name.clone(),
            value_type: guard.value_type,
            watchlist: guard.watchlist.clone(),
            scan_response,
            can_undo_write: guard.last_write_undo.is_some(),
            speed_rate: guard.speed_rate,
            hotkeys: guard.hotkeys.clone(),
            pointer_results: guard.pointer_results.iter().take(120).cloned().collect(),
        })
    }

    pub fn set_hotkeys(&self, cfg: HotkeyConfig) -> Result<HotkeyConfig, String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.hotkeys = cfg.clone();
        Ok(cfg)
    }

    pub fn scan_pointers(
        &self,
        target_addr_hex: &str,
        max_offset: u64,
        max_depth: usize,
    ) -> Result<Vec<PointerChainResult>, String> {
        let pid = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?
        };
        let target_addr = parse_hex_addr(target_addr_hex)?;
        let results = pointer_scanner::scan_pointers_for_target(pid, target_addr, max_offset, max_depth)?;
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.pointer_results = results;
        Ok(guard.pointer_results.iter().take(120).cloned().collect())
    }

    pub fn rescan_pointers(&self, new_target_addr_hex: &str) -> Result<Vec<PointerChainResult>, String> {
        let (pid, candidates) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let pid = guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?;
            if guard.pointer_results.is_empty() {
                return Err("Belum ada kandidat Pointer Scan untuk di-rescan.".to_string());
            }
            (pid, guard.pointer_results.clone())
        };
        let target_addr = parse_hex_addr(new_target_addr_hex)?;
        let survivors = pointer_scanner::rescan_pointer_chains(pid, &candidates, target_addr)?;
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.pointer_results = survivors;
        Ok(guard.pointer_results.iter().take(120).cloned().collect())
    }

    pub fn clear_pointers(&self) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.pointer_results.clear();
        Ok(())
    }

    pub fn add_pointer_watch(
        &self,
        label: String,
        module_name: String,
        base_offset: u64,
        offsets: Vec<u64>,
        value_type: ValueType,
        initial_value: String,
    ) -> Result<Vec<WatchEntry>, String> {
        let (pid_opt, resolved_hex) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            (guard.attached_pid, "???".to_string())
        };
        let mut addr_str = resolved_hex;
        if let Some(pid) = pid_opt {
            if let Ok(mods) = pointer_scanner::list_process_modules(pid) {
                let ps = pointer_scanner::detect_pointer_size(pid);
                if let Some(addr) = pointer_scanner::resolve_pointer_chain(
                    pid,
                    &mods,
                    ps,
                    &module_name,
                    base_offset,
                    &offsets,
                ) {
                    addr_str = format!("0x{addr:X}");
                }
            }
        }
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        let chain_label = if label.trim().is_empty() {
            pointer_scanner::format_pointer_chain(&module_name, base_offset, &offsets)
        } else {
            label.trim().to_string()
        };
        guard.watchlist.push(WatchEntry {
            id: Uuid::new_v4().to_string(),
            label: chain_label,
            address: addr_str,
            value_type,
            current_value: initial_value.clone(),
            frozen: false,
            freeze_value: initial_value,
            pointer_module: Some(module_name),
            pointer_base_offset: Some(base_offset),
            pointer_offsets: offsets,
        });
        Ok(guard.watchlist.clone())
    }

    pub fn attach(&self, pid: u32, name: String) -> Result<(), String> {
        verify_process_access(pid)?;
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(old_pid) = guard.suspended_pid.take() {
            let _ = resume_process(old_pid);
        }
        guard.speed_rate = 1.0;
        guard.attached_pid = Some(pid);
        guard.attached_name = Some(name);
        guard.matches.clear();
        guard.unknown_snapshot = None;
        guard.last_write_undo = None;
        Ok(())
    }

    pub fn detach(&self) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(old_pid) = guard.suspended_pid.take() {
            let _ = resume_process(old_pid);
        }
        guard.speed_rate = 1.0;
        guard.attached_pid = None;
        guard.attached_name = None;
        guard.matches.clear();
        guard.unknown_snapshot = None;
        guard.last_write_undo = None;
        for w in &mut guard.watchlist {
            w.frozen = false;
        }
        Ok(())
    }

    pub fn first_scan(
        &self,
        value_type: ValueType,
        mode: ScanMode,
        target_str: String,
        target_max_str: Option<String>,
    ) -> Result<ScanResponse, String> {
        if matches!(
            mode,
            ScanMode::Increased | ScanMode::Decreased | ScanMode::Changed | ScanMode::Unchanged
        ) {
            return Err(
                "Mode Increased/Decreased/Changed/Unchanged hanya untuk Next Scan. Gunakan Exact, Between, atau Unknown Initial untuk First Scan."
                    .to_string(),
            );
        }
        let pid = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?
        };

        // Case 1: Unknown Initial Value Snapshot (numeric types only)
        if mode == ScanMode::UnknownInitial {
            if value_type.is_variable_len() {
                return Err(
                    "Unknown Initial Value hanya untuk tipe angka (Int32, Float, Double, Int64, Byte)."
                        .to_string(),
                );
            }
            let snap = capture_memory_snapshot(pid)?;
            let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard.value_type = value_type;
            guard.matches.clear();
            guard.unknown_snapshot = Some(snap);
            return Ok(build_scan_response(&guard));
        }

        // Case 2: String / Text (UTF-8 / UTF-16LE) or AoB Pattern Scan
        if value_type.is_variable_len() {
            if mode != ScanMode::Exact {
                return Err("Tipe String (UTF-8/UTF-16) & AoB hanya mendukung Exact / Pattern pada First Scan.".to_string());
            }
            let found = match value_type {
                ValueType::Utf8 => scan_string_utf8(pid, &target_str)?,
                ValueType::Utf16 => scan_string_utf16(pid, &target_str)?,
                ValueType::Aob => {
                    let pat = parse_aob_pattern(&target_str)?;
                    scan_aob_pattern(pid, &pat)?
                }
                _ => unreachable!(),
            };
            let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard.value_type = value_type;
            guard.unknown_snapshot = None;
            guard.matches = found;
            return Ok(build_scan_response(&guard));
        }

        // Case 3: Standard Numeric Scan (Exact / GreaterThan / LessThan / Between)
        let target_bytes = value_type.parse_to_bytes(&target_str)?;
        let target_max_bytes = if mode == ScanMode::Between {
            let max_s = target_max_str
                .filter(|s| !s.trim().is_empty())
                .ok_or("Nilai Max wajib diisi untuk mode Between.")?;
            Some(value_type.parse_to_bytes(&max_s)?)
        } else {
            None
        };

        let found = scan_process_memory(
            pid,
            value_type,
            mode,
            &target_bytes,
            target_max_bytes.as_deref(),
        )?;

        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.value_type = value_type;
        guard.unknown_snapshot = None;
        guard.matches = found;
        Ok(build_scan_response(&guard))
    }

    pub fn next_scan(
        &self,
        mode: ScanMode,
        target_str: Option<String>,
        target_max_str: Option<String>,
    ) -> Result<ScanResponse, String> {
        if mode == ScanMode::UnknownInitial {
            return Err("Unknown Initial hanya untuk First Scan. Pilih Increased/Decreased/Changed/Unchanged/Exact untuk Next Scan.".to_string());
        }

        let (pid, value_type, has_unknown, prev_matches) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let pid = guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?;
            let has_unk = guard.unknown_snapshot.is_some();
            if !has_unk && guard.matches.is_empty() {
                return Err("Belum ada hasil First Scan untuk disaring.".to_string());
            }
            (pid, guard.value_type, has_unk, guard.matches.clone())
        };

        let target_bytes = match mode {
            ScanMode::Exact | ScanMode::GreaterThan | ScanMode::LessThan | ScanMode::Between => {
                let s = target_str
                    .filter(|x| !x.trim().is_empty())
                    .ok_or("Nilai target wajib diisi untuk mode scan ini.")?;
                Some(value_type.parse_to_bytes(&s)?)
            }
            _ => None,
        };
        let target_max_bytes = if mode == ScanMode::Between {
            let s = target_max_str
                .filter(|x| !x.trim().is_empty())
                .ok_or("Nilai Max wajib diisi untuk mode Between.")?;
            Some(value_type.parse_to_bytes(&s)?)
        } else {
            None
        };

        if has_unknown {
            // Take snapshot out temporarily so lock isn't held during ReadProcessMemory
            let snap = {
                let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
                guard
                    .unknown_snapshot
                    .take()
                    .ok_or("Snapshot Unknown Initial tidak ditemukan.")?
            };

            let filtered = filter_unknown_snapshot(
                pid,
                value_type,
                mode,
                target_bytes.as_deref(),
                target_max_bytes.as_deref(),
                &snap,
            );

            match filtered {
                Ok(found) => {
                    let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
                    guard.matches = found;
                    // `snap` is dropped here, immediately freeing snapshot RAM!
                    return Ok(build_scan_response(&guard));
                }
                Err(e) => {
                    // Put snapshot back if read failed
                    if let Ok(mut guard) = self.inner.lock() {
                        guard.unknown_snapshot = Some(snap);
                    }
                    return Err(e);
                }
            }
        }

        let next_matches = filter_existing_matches(
            pid,
            value_type,
            mode,
            target_bytes.as_deref(),
            target_max_bytes.as_deref(),
            &prev_matches,
        )?;

        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.matches = next_matches;
        Ok(build_scan_response(&guard))
    }

    pub fn reset_scan(&self) -> Result<(), String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.matches.clear();
        guard.unknown_snapshot = None;
        Ok(())
    }

    /// Reads live values for the top displayed scan matches WITHOUT overwriting `last_bytes`,
    /// preserving baseline snapshots for subsequent Next Scan (Increased/Decreased/Changed).
    pub fn refresh_top_results(&self) -> Result<ScanResponse, String> {
        let (pid_opt, vtype, total, has_unk, unk_mb, top_snapshot): (
            Option<u32>,
            ValueType,
            usize,
            bool,
            Option<f64>,
            Vec<RawMatch>,
        ) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            if guard.unknown_snapshot.is_some() {
                return Ok(build_scan_response(&guard));
            }
            (
                guard.attached_pid,
                guard.value_type,
                guard.matches.len(),
                false,
                None,
                guard.matches.iter().take(150).cloned().collect(),
            )
        };

        let Some(pid) = pid_opt else {
            return Ok(ScanResponse {
                total_matches: 0,
                truncated: false,
                value_type: vtype,
                items: Vec::new(),
                is_unknown_snapshot: has_unk,
                snapshot_mb: unk_mb,
            });
        };

        let requests: Vec<(u64, usize)> = top_snapshot
            .iter()
            .map(|m| (m.address, m.last_bytes.len().max(vtype.byte_size())))
            .collect();
        let live_results = read_process_batch(pid, &requests);

        let items = top_snapshot
            .iter()
            .zip(live_results.into_iter())
            .map(|(m, live_opt)| {
                let prev = vtype.format_bytes(&m.last_bytes);
                let curr = live_opt
                    .map(|b| vtype.format_bytes(&b))
                    .unwrap_or_else(|| prev.clone());
                ScanResultItem {
                    address: format!("0x{:X}", m.address),
                    value: curr,
                    previous_value: prev,
                }
            })
            .collect();

        Ok(ScanResponse {
            total_matches: total,
            truncated: total > 150,
            value_type: vtype,
            items,
            is_unknown_snapshot: false,
            snapshot_mb: None,
        })
    }

    pub fn write_watch_entry(&self, id: &str, new_value: &str) -> Result<Vec<WatchEntry>, String> {
        let (pid, entry) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let pid = guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?;
            let entry = guard
                .watchlist
                .iter()
                .find(|w| w.id == id)
                .cloned()
                .ok_or("Entri Watchlist tidak ditemukan.")?;
            (pid, entry)
        };

        // Re-resolve live pointer chain right before writing so dynamic addresses never miss!
        let addr = if entry.pointer_module.is_some() {
            let modules = pointer_scanner::list_process_modules(pid).unwrap_or_default();
            let ptr_size = pointer_scanner::detect_pointer_size(pid);
            resolve_watch_address(pid, &modules, ptr_size, &entry)
                .ok_or("Pointer chain saat ini tidak valid / belum ter-resolve di game.")?
        } else {
            parse_hex_addr(&entry.address)?
        };

        let (write_addr, bytes) = prepare_write_job(pid, addr, entry.value_type, new_value)?;
        let prev_bytes = read_process_batch(pid, &[(write_addr, bytes.len())])
            .into_iter()
            .next()
            .flatten();
        write_process_bytes(pid, write_addr, &bytes)?;

        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(prev) = prev_bytes {
            guard.last_write_undo = Some(WriteUndoBatch {
                pid,
                entries: vec![(write_addr, prev)],
                description: format!("{} (0x{:X})", entry.label, addr),
            });
        }
        if let Some(w) = guard.watchlist.iter_mut().find(|w| w.id == id) {
            w.address = format!("0x{addr:X}");
            w.current_value = new_value.to_string();
            w.freeze_value = new_value.to_string();
        }
        Ok(guard.watchlist.clone())
    }

    pub fn write_value(
        &self,
        address_hex: &str,
        value_type: ValueType,
        new_value: &str,
    ) -> Result<(), String> {
        let pid = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?
        };
        let addr = parse_hex_addr(address_hex)?;
        let (write_addr, bytes) = prepare_write_job(pid, addr, value_type, new_value)?;

        let prev_bytes = read_process_batch(pid, &[(write_addr, bytes.len())])
            .into_iter()
            .next()
            .flatten();
        write_process_bytes(pid, write_addr, &bytes)?;

        if let Ok(mut guard) = self.inner.lock() {
            if let Some(prev) = prev_bytes {
                guard.last_write_undo = Some(WriteUndoBatch {
                    pid,
                    entries: vec![(write_addr, prev)],
                    description: format!("0x{:X}", addr),
                });
            }
            for w in &mut guard.watchlist {
                if w.address.eq_ignore_ascii_case(address_hex) {
                    w.current_value = new_value.to_string();
                    w.freeze_value = new_value.to_string();
                }
            }
        }
        Ok(())
    }

    pub fn write_all_matches(&self, new_value: &str) -> Result<usize, String> {
        let (pid, vtype, addrs): (u32, ValueType, Vec<u64>) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let pid = guard
                .attached_pid
                .ok_or("Belum attach ke proses game mana pun.")?;
            if guard.matches.is_empty() {
                return Err("Tidak ada hasil scan untuk ditulis.".to_string());
            }
            if guard.matches.len() > 25 {
                return Err(format!(
                    "Terlalu banyak alamat ({}) — saring dengan Next Scan hingga <= 25 alamat dulu demi keamanan.",
                    guard.matches.len()
                ));
            }
            (
                pid,
                guard.value_type,
                guard.matches.iter().map(|m| m.address).collect(),
            )
        };

        let mut write_jobs: Vec<(u64, Vec<u8>)> = Vec::with_capacity(addrs.len());
        for &a in &addrs {
            write_jobs.push(prepare_write_job(pid, a, vtype, new_value)?);
        }

        let read_reqs: Vec<(u64, usize)> = write_jobs
            .iter()
            .map(|(a, b)| (*a, b.len()))
            .collect();
        let prevs = read_process_batch(pid, &read_reqs);
        let undo_entries: Vec<(u64, Vec<u8>)> = write_jobs
            .iter()
            .zip(prevs.into_iter())
            .filter_map(|((a, _), opt)| opt.map(|b| (*a, b)))
            .collect();

        write_process_batch(pid, &write_jobs)?;

        if let Ok(mut guard) = self.inner.lock() {
            if !undo_entries.is_empty() {
                guard.last_write_undo = Some(WriteUndoBatch {
                    pid,
                    entries: undo_entries,
                    description: format!("{} alamat hasil scan", addrs.len()),
                });
            }
        }
        Ok(addrs.len())
    }

    pub fn undo_last_write(&self) -> Result<String, String> {
        let batch = {
            let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            let Some(b) = guard.last_write_undo.take() else {
                return Err("Tidak ada penulisan memori terakhir untuk di-Undo.".to_string());
            };
            if guard.attached_pid != Some(b.pid) {
                return Err("Proses game sudah berubah sejak penulisan terakhir.".to_string());
            }
            b
        };
        write_process_batch(batch.pid, &batch.entries)?;
        Ok(format!(
            "Undo berhasil: nilai asli dikembalikan untuk {} ({} alamat).",
            batch.description,
            batch.entries.len()
        ))
    }

    pub fn add_watch(
        &self,
        label: String,
        address_hex: String,
        value_type: ValueType,
        initial_value: String,
    ) -> Result<Vec<WatchEntry>, String> {
        let _ = parse_hex_addr(&address_hex)?;
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.watchlist.push(WatchEntry {
            id: Uuid::new_v4().to_string(),
            label: if label.trim().is_empty() {
                format!("Addr {}", address_hex)
            } else {
                label.trim().to_string()
            },
            address: address_hex,
            value_type,
            current_value: initial_value.clone(),
            frozen: false,
            freeze_value: initial_value,
            pointer_module: None,
            pointer_base_offset: None,
            pointer_offsets: Vec::new(),
        });
        Ok(guard.watchlist.clone())
    }

    pub fn update_watch(
        &self,
        id: String,
        label: Option<String>,
        frozen: Option<bool>,
        freeze_value: Option<String>,
    ) -> Result<Vec<WatchEntry>, String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        if let Some(entry) = guard.watchlist.iter_mut().find(|w| w.id == id) {
            if let Some(l) = label {
                entry.label = l;
            }
            if let Some(fv) = freeze_value {
                entry.freeze_value = fv;
            }
            if let Some(fr) = frozen {
                entry.frozen = fr;
            }
        }
        Ok(guard.watchlist.clone())
    }

    pub fn remove_watch(&self, id: String) -> Result<Vec<WatchEntry>, String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.watchlist.retain(|w| w.id != id);
        Ok(guard.watchlist.clone())
    }

    pub fn refresh_watchlist(&self) -> Result<Vec<WatchEntry>, String> {
        let (pid_opt, snapshot) = {
            let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
            (guard.attached_pid, guard.watchlist.clone())
        };
        let Some(pid) = pid_opt else {
            return Ok(snapshot);
        };

        let has_ptr = snapshot.iter().any(|w| w.pointer_module.is_some());
        let modules = if has_ptr {
            pointer_scanner::list_process_modules(pid).unwrap_or_default()
        } else {
            Vec::new()
        };
        let ptr_size = if has_ptr {
            pointer_scanner::detect_pointer_size(pid)
        } else {
            8
        };

        let mut resolved_addrs: Vec<Option<u64>> = Vec::with_capacity(snapshot.len());
        let mut requests: Vec<(usize, u64, usize)> = Vec::new();
        for (i, w) in snapshot.iter().enumerate() {
            let addr_opt = resolve_watch_address(pid, &modules, ptr_size, w);
            resolved_addrs.push(addr_opt);
            if let Some(addr) = addr_opt {
                requests.push((i, addr, w.value_type.watch_read_len(&w.freeze_value)));
            }
        }

        let batch_args: Vec<(u64, usize)> = requests.iter().map(|&(_, a, s)| (a, s)).collect();
        let reads = read_process_batch(pid, &batch_args);

        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        for (idx, addr_opt) in resolved_addrs.into_iter().enumerate() {
            if let Some(w) = guard.watchlist.get_mut(idx) {
                if w.pointer_module.is_some() {
                    w.address = addr_opt
                        .map(|a| format!("0x{a:X}"))
                        .unwrap_or_else(|| "???".to_string());
                }
            }
        }
        for ((idx, _, _), data_opt) in requests.into_iter().zip(reads.into_iter()) {
            if let Some(bytes) = data_opt {
                if let Some(w) = guard.watchlist.get_mut(idx) {
                    w.current_value = w.value_type.format_bytes(&bytes);
                }
            }
        }
        Ok(guard.watchlist.clone())
    }

    pub fn set_watchlist(&self, entries: Vec<WatchEntry>) -> Result<Vec<WatchEntry>, String> {
        let mut guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        guard.watchlist = entries;
        Ok(guard.watchlist.clone())
    }

    pub fn save_cheat_table(
        &self,
        paths: &PortablePaths,
        table_name: &str,
    ) -> Result<String, String> {
        let guard = self.inner.lock().map_err(|_| "Lock error".to_string())?;
        let clean = sanitize_table_name(table_name);
        if clean.is_empty() {
            return Err("Nama Cheat Table tidak boleh kosong.".to_string());
        }
        let table = CheatTableFile {
            name: table_name.trim().to_string(),
            process_name: guard.attached_name.clone().unwrap_or_default(),
            updated_at: Utc::now().to_rfc3339(),
            entries: guard.watchlist.clone(),
        };
        let file_path = paths.cheat_tables_dir.join(format!("{clean}.json"));
        let json = serde_json::to_string_pretty(&table).map_err(|e| e.to_string())?;
        fs::write(&file_path, json).map_err(|e| format!("Gagal menyimpan Cheat Table: {e}"))?;
        Ok(file_path.to_string_lossy().to_string())
    }

    pub fn list_cheat_tables(paths: &PortablePaths) -> Result<Vec<CheatTableFile>, String> {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir(&paths.cheat_tables_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(tbl) = serde_json::from_str::<CheatTableFile>(&raw) {
                            out.push(tbl);
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    pub fn load_cheat_table(
        &self,
        paths: &PortablePaths,
        table_name: &str,
    ) -> Result<Vec<WatchEntry>, String> {
        let clean = sanitize_table_name(table_name);
        let file_path = paths.cheat_tables_dir.join(format!("{clean}.json"));
        let raw = fs::read_to_string(&file_path)
            .map_err(|e| format!("Gagal membaca Cheat Table: {e}"))?;
        let mut tbl: CheatTableFile = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        for e in &mut tbl.entries {
            e.frozen = false;
        }
        self.set_watchlist(tbl.entries)
    }

    pub fn delete_cheat_table(paths: &PortablePaths, table_name: &str) -> Result<(), String> {
        let clean = sanitize_table_name(table_name);
        let file_path = paths.cheat_tables_dir.join(format!("{clean}.json"));
        if file_path.exists() {
            fs::remove_file(file_path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

fn build_scan_response(guard: &ScannerInner) -> ScanResponse {
    if let Some(ref snap) = guard.unknown_snapshot {
        let step = guard.value_type.align().max(1);
        let estimated = snap.total_bytes / step;
        let mb = ((snap.total_bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        return ScanResponse {
            total_matches: estimated,
            truncated: true,
            value_type: guard.value_type,
            items: Vec::new(),
            is_unknown_snapshot: true,
            snapshot_mb: Some(mb),
        };
    }

    const MAX_DISPLAY: usize = 150;
    let total = guard.matches.len();
    let items = guard
        .matches
        .iter()
        .take(MAX_DISPLAY)
        .map(|m| {
            let val = guard.value_type.format_bytes(&m.last_bytes);
            ScanResultItem {
                address: format!("0x{:X}", m.address),
                value: val.clone(),
                previous_value: val,
            }
        })
        .collect();
    ScanResponse {
        total_matches: total,
        truncated: total > MAX_DISPLAY,
        value_type: guard.value_type,
        items,
        is_unknown_snapshot: false,
        snapshot_mb: None,
    }
}

fn parse_hex_addr(s: &str) -> Result<u64, String> {
    let trimmed = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(trimmed, 16).map_err(|_| format!("Alamat hex tidak valid: {s}"))
}

/// Builds the concrete `(write_address, payload_bytes)` for a memory write.
/// For `XorI32` (Unity ObscuredInt `[key, hidden]`), preserves the live crypto key at `addr`
/// and writes `new_val ^ key` at `addr + 4`.
fn prepare_write_job(
    pid: u32,
    addr: u64,
    value_type: ValueType,
    new_value: &str,
) -> Result<(u64, Vec<u8>), String> {
    if value_type == ValueType::XorI32 {
        let desired = new_value
            .trim()
            .parse::<i32>()
            .map_err(|_| format!("Nilai XOR Int32 tidak valid: {new_value}"))?;
        let key_bytes = read_process_batch(pid, &[(addr, 4)])
            .into_iter()
            .next()
            .flatten()
            .ok_or("Gagal membaca crypto key XOR dari memori.")?;
        let key = i32::from_le_bytes([key_bytes[0], key_bytes[1], key_bytes[2], key_bytes[3]]);
        let encoded = desired ^ key;
        return Ok((addr.saturating_add(4), encoded.to_le_bytes().to_vec()));
    }
    let mut bytes = value_type.parse_to_bytes(new_value)?;
    if value_type == ValueType::Utf8 {
        bytes.push(0);
    } else if value_type == ValueType::Utf16 {
        bytes.extend_from_slice(&[0, 0]);
    }
    Ok((addr, bytes))
}

fn resolve_watch_address(
    pid: u32,
    modules: &[pointer_scanner::ProcessModuleInfo],
    ptr_size: usize,
    w: &WatchEntry,
) -> Option<u64> {
    if let (Some(ref mod_name), Some(base_off)) = (&w.pointer_module, w.pointer_base_offset) {
        return pointer_scanner::resolve_pointer_chain(
            pid,
            modules,
            ptr_size,
            mod_name,
            base_off,
            &w.pointer_offsets,
        );
    }
    parse_hex_addr(&w.address).ok()
}

pub fn vk_from_key_name(name: &str) -> Option<i32> {
    match name.trim().to_uppercase().as_str() {
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "PAUSE" => Some(0x13),
        "INSERT" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "NUMPAD0" => Some(0x60),
        "NUMPAD1" => Some(0x61),
        "NUMPAD2" => Some(0x62),
        "NUMPAD3" => Some(0x63),
        _ => None,
    }
}

#[cfg(windows)]
fn is_vk_down(vk: i32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn is_vk_down(_vk: i32) -> bool {
    false
}

fn sanitize_table_name(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn find_aob_in_slice(buf: &[u8], pattern: &[Option<u8>]) -> Vec<usize> {
    let plen = pattern.len();
    if plen == 0 || buf.len() < plen {
        return Vec::new();
    }
    let first_concrete = pattern.iter().position(|p| p.is_some()).unwrap_or(0);
    let anchor = pattern[first_concrete].unwrap();
    let mut out = Vec::new();
    let limit = buf.len() - plen;
    let mut i = 0usize;
    while i <= limit {
        if buf[i + first_concrete] == anchor {
            let mut matched = true;
            for (k, p) in pattern.iter().enumerate() {
                if let Some(expected) = p {
                    if buf[i + k] != *expected {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                out.push(i);
            }
        }
        i += 1;
    }
    out
}

fn find_utf8_ci_in_slice(buf: &[u8], needle_lower: &[u8]) -> Vec<usize> {
    let nlen = needle_lower.len();
    if nlen == 0 || buf.len() < nlen {
        return Vec::new();
    }
    let first = needle_lower[0];
    let mut out = Vec::new();
    let limit = buf.len() - nlen;
    let mut i = 0usize;
    while i <= limit {
        if buf[i].to_ascii_lowercase() == first {
            let mut ok = true;
            for k in 1..nlen {
                if buf[i + k].to_ascii_lowercase() != needle_lower[k] {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push(i);
            }
        }
        i += 1;
    }
    out
}

fn find_utf16_ci_in_slice(buf: &[u8], needle_lower: &[u16]) -> Vec<usize> {
    let nbytes = needle_lower.len() * 2;
    if nbytes == 0 || buf.len() < nbytes {
        return Vec::new();
    }
    let first = needle_lower[0];
    let mut out = Vec::new();
    let limit = buf.len() - nbytes;
    let mut i = 0usize;
    while i <= limit {
        let u0 = u16::from_le_bytes([buf[i], buf[i + 1]]);
        let u0_low = if u0 < 128 { (u0 as u8).to_ascii_lowercase() as u16 } else { u0 };
        if u0_low == first {
            let mut ok = true;
            for k in 1..needle_lower.len() {
                let off = i + k * 2;
                let uk = u16::from_le_bytes([buf[off], buf[off + 1]]);
                let uk_low = if uk < 128 {
                    (uk as u8).to_ascii_lowercase() as u16
                } else {
                    uk
                };
                if uk_low != needle_lower[k] {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push(i);
            }
        }
        i += 2;
    }
    out
}

// ============================================================================
// Windows Native Memory & Process Control API (windows-sys)
// ============================================================================

#[cfg(windows)]
fn call_nt_process_fn(pid: u32, proc_name: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME};

    type NtProcFn = unsafe extern "system" fn(HANDLE) -> i32;

    unsafe {
        let hmod = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
        if hmod.is_null() {
            return Err("Gagal memuat ntdll.dll.".to_string());
        }
        let fn_ptr = GetProcAddress(hmod, proc_name.as_ptr());
        let Some(raw_fn) = fn_ptr else {
            return Err("Fungsi kontrol proses tidak tersedia di OS ini.".to_string());
        };
        let func: NtProcFn = std::mem::transmute(raw_fn);

        let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
        if h.is_null() {
            return Err(format!(
                "Tidak bisa mengontrol kecepatan proses PID {pid} (butuh hak akses proses yang sama / Administrator)."
            ));
        }
        let status = func(h);
        CloseHandle(h);
        if status < 0 {
            return Err(format!("Kontrol proses gagal (NTSTATUS 0x{:X}).", status as u32));
        }
        Ok(())
    }
}

#[cfg(windows)]
fn suspend_process(pid: u32) -> Result<(), String> {
    call_nt_process_fn(pid, b"NtSuspendProcess\0")
}

#[cfg(windows)]
fn resume_process(pid: u32) -> Result<(), String> {
    call_nt_process_fn(pid, b"NtResumeProcess\0")
}

#[cfg(windows)]
pub fn list_processes() -> Result<Vec<ProcessInfo>, String> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return Err("Gagal mengambil snapshot proses Windows.".to_string());
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        let mut list = Vec::new();
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let pid = entry.th32ProcessID;
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);

                if pid > 4 && !name.is_empty() {
                    let mut mem_mb = 0.0;
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
                    if !h.is_null() {
                        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                        pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                        if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                            mem_mb = (pmc.WorkingSetSize as f64) / (1024.0 * 1024.0);
                        }
                        CloseHandle(h);
                    }
                    list.push(ProcessInfo {
                        pid,
                        name,
                        memory_mb: (mem_mb * 10.0).round() / 10.0,
                    });
                }

                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        list.sort_by(|a, b| {
            b.memory_mb
                .partial_cmp(&a.memory_mb)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(list)
    }
}

#[cfg(windows)]
fn verify_process_access(pid: u32) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
        PROCESS_VM_WRITE,
    };

    unsafe {
        let h = OpenProcess(
            PROCESS_QUERY_INFORMATION | PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION,
            0,
            pid,
        );
        if h.is_null() {
            return Err(format!(
                "Tidak bisa mengakses memori proses PID {pid}. Pastikan game masih berjalan (atau jalankan RINIGTool sebagai Administrator jika game berjalan dengan hak admin)."
            ));
        }
        CloseHandle(h);
        Ok(())
    }
}

#[cfg(windows)]
fn capture_memory_snapshot(pid: u32) -> Result<UnknownSnapshot, String> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{
        VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    const MAX_SNAPSHOT_BYTES: usize = 512 * 1024 * 1024; // 512 MB cap to stay light on RAM
    const MAX_SINGLE_REGION: usize = 48 * 1024 * 1024;

    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return Err(format!("Gagal membuka proses PID {pid} untuk snapshot."));
        }

        let mut regions = Vec::new();
        let mut total_bytes = 0usize;
        let mut addr: usize = 0x10000;
        let max_addr: usize = 0x7FFF_FFFF_0000;
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let mbi_size = size_of::<MEMORY_BASIC_INFORMATION>();

        while addr < max_addr && total_bytes < MAX_SNAPSHOT_BYTES {
            let ret = VirtualQueryEx(h, addr as *const c_void, &mut mbi, mbi_size);
            if ret == 0 {
                break;
            }
            let region_base = mbi.BaseAddress as usize;
            let region_size = mbi.RegionSize;
            let next_addr = region_base.saturating_add(region_size);
            if next_addr <= addr {
                break;
            }

            let writable = (mbi.Protect
                & (PAGE_READWRITE
                    | PAGE_WRITECOPY
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY))
                != 0;
            let blocked = (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0;

            if mbi.State == MEM_COMMIT
                && writable
                && !blocked
                && region_size > 0
                && region_size <= MAX_SINGLE_REGION
                && total_bytes + region_size <= MAX_SNAPSHOT_BYTES
            {
                let mut buf = vec![0u8; region_size];
                let mut bytes_read = 0usize;
                let ok = ReadProcessMemory(
                    h,
                    region_base as *const c_void,
                    buf.as_mut_ptr() as *mut c_void,
                    region_size,
                    &mut bytes_read,
                );
                if ok != 0 && bytes_read > 0 {
                    buf.truncate(bytes_read);
                    total_bytes += bytes_read;
                    regions.push((region_base as u64, buf));
                }
            }
            addr = next_addr;
        }

        CloseHandle(h);
        if regions.is_empty() {
            return Err("Tidak ada region memori yang bisa di-snapshot pada proses ini.".to_string());
        }
        Ok(UnknownSnapshot {
            regions,
            total_bytes,
        })
    }
}

#[cfg(windows)]
fn filter_unknown_snapshot(
    pid: u32,
    value_type: ValueType,
    mode: ScanMode,
    target_bytes: Option<&[u8]>,
    target_max_bytes: Option<&[u8]>,
    snap: &UnknownSnapshot,
) -> Result<Vec<RawMatch>, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

    const MAX_MATCHES: usize = 300_000;

    unsafe {
        let h = OpenProcess(PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return Err(format!("Gagal membaca ulang memori proses PID {pid}."));
        }

        let val_size = value_type.byte_size();
        let step = value_type.align();
        let mut live_buf: Vec<u8> = Vec::new();
        let mut matches = Vec::new();

        for (base_addr, prev_buf) in &snap.regions {
            if matches.len() >= MAX_MATCHES {
                break;
            }
            if live_buf.len() < prev_buf.len() {
                live_buf.resize(prev_buf.len(), 0);
            }
            let mut bytes_read = 0usize;
            let ok = ReadProcessMemory(
                h,
                *base_addr as *const c_void,
                live_buf.as_mut_ptr() as *mut c_void,
                prev_buf.len(),
                &mut bytes_read,
            );
            if ok == 0 || bytes_read < val_size {
                continue;
            }
            let len = bytes_read.min(prev_buf.len());
            let mut i = 0usize;
            while i + val_size <= len {
                let curr_s = &live_buf[i..i + val_size];
                let prev_s = &prev_buf[i..i + val_size];
                if value_type.compare_bytes(curr_s, prev_s, mode, target_bytes, target_max_bytes) {
                    matches.push(RawMatch {
                        address: base_addr + i as u64,
                        last_bytes: curr_s.to_vec(),
                    });
                    if matches.len() >= MAX_MATCHES {
                        break;
                    }
                }
                i += step;
            }
        }

        CloseHandle(h);
        Ok(matches)
    }
}

#[cfg(windows)]
fn scan_writable_regions<F>(pid: u32, mut on_chunk: F) -> Result<(), String>
where
    F: FnMut(u64, &[u8]) -> bool,
{
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Memory::{
        VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READWRITE,
        PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READWRITE, PAGE_WRITECOPY,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    const CHUNK_SIZE: usize = 4 * 1024 * 1024;

    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return Err(format!("Gagal membuka proses PID {pid} untuk scan."));
        }

        let mut addr: usize = 0x10000;
        let max_addr: usize = 0x7FFF_FFFF_0000;
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let mbi_size = size_of::<MEMORY_BASIC_INFORMATION>();
        let mut buf: Vec<u8> = Vec::new();
        let mut keep_going = true;

        while addr < max_addr && keep_going {
            let ret = VirtualQueryEx(h, addr as *const c_void, &mut mbi, mbi_size);
            if ret == 0 {
                break;
            }
            let region_base = mbi.BaseAddress as usize;
            let region_size = mbi.RegionSize;
            let next_addr = region_base.saturating_add(region_size);
            if next_addr <= addr {
                break;
            }

            let writable = (mbi.Protect
                & (PAGE_READWRITE
                    | PAGE_WRITECOPY
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY))
                != 0;
            let blocked = (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0;

            if mbi.State == MEM_COMMIT && writable && !blocked && region_size > 0 {
                let mut offset = 0usize;
                while offset < region_size && keep_going {
                    let to_read = (region_size - offset).min(CHUNK_SIZE);
                    if buf.len() < to_read {
                        buf.resize(to_read, 0);
                    }
                    let mut bytes_read = 0usize;
                    let ok = ReadProcessMemory(
                        h,
                        (region_base + offset) as *const c_void,
                        buf.as_mut_ptr() as *mut c_void,
                        to_read,
                        &mut bytes_read,
                    );
                    if ok != 0 && bytes_read > 0 {
                        keep_going = on_chunk((region_base + offset) as u64, &buf[..bytes_read]);
                    }
                    offset += to_read;
                }
            }
            addr = next_addr;
        }

        CloseHandle(h);
        Ok(())
    }
}

#[cfg(windows)]
fn scan_process_memory(
    pid: u32,
    value_type: ValueType,
    mode: ScanMode,
    target_bytes: &[u8],
    target_max_bytes: Option<&[u8]>,
) -> Result<Vec<RawMatch>, String> {
    const MAX_MATCHES: usize = 300_000;
    let val_size = value_type.byte_size();
    let step = value_type.align();
    let mut matches = Vec::new();

    scan_writable_regions(pid, |base, buf| {
        let mut i = 0usize;
        while i + val_size <= buf.len() {
            let slice = &buf[i..i + val_size];
            if value_type.compare_bytes(slice, slice, mode, Some(target_bytes), target_max_bytes) {
                matches.push(RawMatch {
                    address: base + i as u64,
                    last_bytes: slice.to_vec(),
                });
                if matches.len() >= MAX_MATCHES {
                    return false;
                }
            }
            i += step;
        }
        true
    })?;

    Ok(matches)
}

#[cfg(windows)]
fn scan_string_utf8(pid: u32, needle: &str) -> Result<Vec<RawMatch>, String> {
    if needle.is_empty() {
        return Err("Masukkan teks UTF-8 yang ingin dicari.".to_string());
    }
    const MAX_MATCHES: usize = 50_000;
    let lower: Vec<u8> = needle.as_bytes().iter().map(|b| b.to_ascii_lowercase()).collect();
    let nlen = lower.len();
    let mut matches = Vec::new();

    scan_writable_regions(pid, |base, buf| {
        for off in find_utf8_ci_in_slice(buf, &lower) {
            let end = (off + nlen.max(24)).min(buf.len());
            matches.push(RawMatch {
                address: base + off as u64,
                last_bytes: buf[off..end].to_vec(),
            });
            if matches.len() >= MAX_MATCHES {
                return false;
            }
        }
        true
    })?;

    Ok(matches)
}

#[cfg(windows)]
fn scan_string_utf16(pid: u32, needle: &str) -> Result<Vec<RawMatch>, String> {
    if needle.is_empty() {
        return Err("Masukkan teks UTF-16 yang ingin dicari.".to_string());
    }
    const MAX_MATCHES: usize = 50_000;
    let lower: Vec<u16> = needle
        .encode_utf16()
        .map(|u| if u < 128 { (u as u8).to_ascii_lowercase() as u16 } else { u })
        .collect();
    let nbytes = lower.len() * 2;
    let mut matches = Vec::new();

    scan_writable_regions(pid, |base, buf| {
        for off in find_utf16_ci_in_slice(buf, &lower) {
            let end = (off + nbytes.max(48)).min(buf.len());
            matches.push(RawMatch {
                address: base + off as u64,
                last_bytes: buf[off..end].to_vec(),
            });
            if matches.len() >= MAX_MATCHES {
                return false;
            }
        }
        true
    })?;

    Ok(matches)
}

#[cfg(windows)]
fn scan_aob_pattern(pid: u32, pattern: &[Option<u8>]) -> Result<Vec<RawMatch>, String> {
    const MAX_MATCHES: usize = 50_000;
    let plen = pattern.len();
    let mut matches = Vec::new();

    scan_writable_regions(pid, |base, buf| {
        for off in find_aob_in_slice(buf, pattern) {
            matches.push(RawMatch {
                address: base + off as u64,
                last_bytes: buf[off..off + plen].to_vec(),
            });
            if matches.len() >= MAX_MATCHES {
                return false;
            }
        }
        true
    })?;

    Ok(matches)
}

#[cfg(windows)]
fn filter_existing_matches(
    pid: u32,
    value_type: ValueType,
    mode: ScanMode,
    target_bytes: Option<&[u8]>,
    target_max_bytes: Option<&[u8]>,
    prev_matches: &[RawMatch],
) -> Result<Vec<RawMatch>, String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

    unsafe {
        let h = OpenProcess(PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return Err(format!("Gagal membaca ulang memori proses PID {pid}."));
        }

        let mut next = Vec::new();

        for m in prev_matches {
            let read_len = m.last_bytes.len().max(value_type.byte_size());
            let mut buf = vec![0u8; read_len];
            let mut bytes_read = 0usize;
            let ok = ReadProcessMemory(
                h,
                m.address as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                read_len,
                &mut bytes_read,
            );
            if ok != 0
                && bytes_read == read_len
                && value_type.compare_bytes(&buf, &m.last_bytes, mode, target_bytes, target_max_bytes)
            {
                next.push(RawMatch {
                    address: m.address,
                    last_bytes: buf,
                });
            }
        }

        CloseHandle(h);
        Ok(next)
    }
}

#[cfg(windows)]
fn read_process_batch(pid: u32, items: &[(u64, usize)]) -> Vec<Option<Vec<u8>>> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

    if items.is_empty() {
        return Vec::new();
    }

    unsafe {
        let h = OpenProcess(PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return vec![None; items.len()];
        }
        let mut results = Vec::with_capacity(items.len());
        for &(addr, size) in items {
            let mut buf = vec![0u8; size];
            let mut read = 0usize;
            let ok = ReadProcessMemory(
                h,
                addr as *const c_void,
                buf.as_mut_ptr() as *mut c_void,
                size,
                &mut read,
            );
            if ok != 0 && read == size {
                results.push(Some(buf));
            } else {
                results.push(None);
            }
        }
        CloseHandle(h);
        results
    }
}

#[cfg(windows)]
fn write_process_batch(pid: u32, items: &[(u64, Vec<u8>)]) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_WRITE,
    };

    if items.is_empty() {
        return Ok(());
    }

    unsafe {
        let h = OpenProcess(PROCESS_VM_WRITE | PROCESS_VM_OPERATION, 0, pid);
        if h.is_null() {
            return Err("Gagal membuka proses untuk tulis memori".to_string());
        }
        for (addr, data) in items {
            let mut written = 0usize;
            let _ = WriteProcessMemory(
                h,
                *addr as *const c_void,
                data.as_ptr() as *const c_void,
                data.len(),
                &mut written,
            );
        }
        CloseHandle(h);
        Ok(())
    }
}

#[cfg(windows)]
fn write_process_bytes(pid: u32, addr: u64, data: &[u8]) -> Result<(), String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_WRITE,
    };

    unsafe {
        let h = OpenProcess(PROCESS_VM_WRITE | PROCESS_VM_OPERATION, 0, pid);
        if h.is_null() {
            return Err("Gagal membuka proses untuk tulis memori".to_string());
        }
        let mut written = 0usize;
        let ok = WriteProcessMemory(
            h,
            addr as *const c_void,
            data.as_ptr() as *const c_void,
            data.len(),
            &mut written,
        );
        CloseHandle(h);
        if ok == 0 || written != data.len() {
            return Err("Gagal menulis ke alamat memori".to_string());
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn suspend_process(_pid: u32) -> Result<(), String> {
    Err("Kontrol proses hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn resume_process(_pid: u32) -> Result<(), String> {
    Ok(())
}
#[cfg(not(windows))]
pub fn list_processes() -> Result<Vec<ProcessInfo>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn verify_process_access(_pid: u32) -> Result<(), String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn capture_memory_snapshot(_pid: u32) -> Result<UnknownSnapshot, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn filter_unknown_snapshot(
    _pid: u32,
    _v: ValueType,
    _m: ScanMode,
    _t: Option<&[u8]>,
    _tm: Option<&[u8]>,
    _s: &UnknownSnapshot,
) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn scan_process_memory(
    _pid: u32,
    _v: ValueType,
    _m: ScanMode,
    _t: &[u8],
    _tm: Option<&[u8]>,
) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn scan_string_utf8(_pid: u32, _needle: &str) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn scan_string_utf16(_pid: u32, _needle: &str) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn scan_aob_pattern(_pid: u32, _pattern: &[Option<u8>]) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn filter_existing_matches(
    _pid: u32,
    _v: ValueType,
    _m: ScanMode,
    _t: Option<&[u8]>,
    _tm: Option<&[u8]>,
    _p: &[RawMatch],
) -> Result<Vec<RawMatch>, String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn read_process_batch(_pid: u32, items: &[(u64, usize)]) -> Vec<Option<Vec<u8>>> {
    vec![None; items.len()]
}
#[cfg(not(windows))]
fn write_process_batch(_pid: u32, _items: &[(u64, Vec<u8>)]) -> Result<(), String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
fn write_process_bytes(_pid: u32, _addr: u64, _data: &[u8]) -> Result<(), String> {
    Err("Memory Scanner hanya didukung di Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_type_parse_format_and_compare() {
        let b1 = ValueType::I32.parse_to_bytes("100").unwrap();
        let b2 = ValueType::I32.parse_to_bytes("250").unwrap();
        let b3 = ValueType::I32.parse_to_bytes("300").unwrap();
        assert_eq!(ValueType::I32.format_bytes(&b1), "100");
        assert!(ValueType::I32.compare_bytes(&b2, &b1, ScanMode::Increased, None, None));
        assert!(ValueType::I32.compare_bytes(&b1, &b2, ScanMode::Decreased, None, None));
        assert!(ValueType::I32.compare_bytes(&b2, &b1, ScanMode::Exact, Some(&b2), None));
        assert!(ValueType::I32.compare_bytes(&b2, &b1, ScanMode::Between, Some(&b1), Some(&b3)));
        assert!(!ValueType::I32.compare_bytes(&b2, &b1, ScanMode::Unchanged, None, None));

        let f1 = ValueType::F32.parse_to_bytes("99.5").unwrap();
        let f2 = ValueType::F32.parse_to_bytes("99.501").unwrap();
        assert!(ValueType::F32.compare_bytes(&f2, &f1, ScanMode::Exact, Some(&f1), None));
    }

    #[test]
    fn parse_aob_and_string_scanners() {
        let pat = parse_aob_pattern("48 8B ?? 00 ?").unwrap();
        assert_eq!(pat, vec![Some(0x48), Some(0x8B), None, Some(0x00), None]);
        let mem = [0x00, 0x48, 0x8B, 0xFE, 0x00, 0x99, 0x48];
        assert_eq!(find_aob_in_slice(&mem, &pat), vec![1]);

        let text = b"Player_Gold_Amount=999";
        assert_eq!(find_utf8_ci_in_slice(text, b"gold"), vec![7]);

        let u16_bytes: Vec<u8> = "HeroHP"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let needle: Vec<u16> = "hero".encode_utf16().collect();
        assert_eq!(find_utf16_ci_in_slice(&u16_bytes, &needle), vec![0]);
    }

    #[test]
    fn parse_hex_addresses_safely() {
        assert_eq!(parse_hex_addr("0x7FF6A1B2C3D4").unwrap(), 0x7FF6A1B2C3D4);
        assert_eq!(parse_hex_addr("1000").unwrap(), 0x1000);
        assert!(parse_hex_addr("not_hex").is_err());
    }

    #[test]
    fn rgss_fixnum_and_xor_obscured_int() {
        // RGSS Fixnum: 500 -> 1001 ((500 << 1) | 1)
        let enc500 = ValueType::Rgss.parse_to_bytes("500").unwrap();
        assert_eq!(i32::from_le_bytes([enc500[0], enc500[1], enc500[2], enc500[3]]), 1001);
        assert_eq!(ValueType::Rgss.format_bytes(&enc500), "500");

        let enc800 = ValueType::Rgss.parse_to_bytes("800").unwrap();
        assert!(ValueType::Rgss.compare_bytes(&enc800, &enc500, ScanMode::Increased, None, None));
        assert!(ValueType::Rgss.compare_bytes(&enc500, &enc500, ScanMode::Exact, Some(&enc500), None));

        // Even raw value (Ruby object pointer) must be rejected by Rgss compare_bytes
        let even_ptr = 1000i32.to_le_bytes();
        assert!(!ValueType::Rgss.compare_bytes(&even_ptr, &enc500, ScanMode::Changed, None, None));

        // XOR ObscuredInt: key = 0x12345678, value = 750
        let key: i32 = 0x12345678;
        let hidden: i32 = 750 ^ key;
        let mut cell = Vec::new();
        cell.extend_from_slice(&key.to_le_bytes());
        cell.extend_from_slice(&hidden.to_le_bytes());
        assert_eq!(ValueType::XorI32.format_bytes(&cell), "750");
        let target750 = ValueType::XorI32.parse_to_bytes("750").unwrap();
        assert!(ValueType::XorI32.compare_bytes(&cell, &cell, ScanMode::Exact, Some(&target750), None));

        // Zero key must be rejected to avoid false positives
        let mut zero_key_cell = Vec::new();
        zero_key_cell.extend_from_slice(&0i32.to_le_bytes());
        zero_key_cell.extend_from_slice(&750i32.to_le_bytes());
        assert!(!ValueType::XorI32.compare_bytes(&zero_key_cell, &zero_key_cell, ScanMode::Exact, Some(&target750), None));
    }
}
