use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessModuleInfo {
    pub name: String,
    pub base_addr: u64,
    pub size: u64,
    pub is_system: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerChainResult {
    pub module_name: String,
    pub base_offset: u64,
    pub offsets: Vec<u64>,
    pub resolved_address: String,
    pub display_chain: String,
}

pub fn format_pointer_chain(module_name: &str, base_offset: u64, offsets: &[u64]) -> String {
    if offsets.is_empty() {
        return format!("{module_name}+0x{base_offset:X}");
    }
    let offs = offsets
        .iter()
        .map(|o| format!("+0x{o:X}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{module_name}+0x{base_offset:X} → [{offs}]")
}

/// Resolves a static module pointer chain against live process memory.
pub fn resolve_pointer_chain(
    pid: u32,
    modules: &[ProcessModuleInfo],
    ptr_size: usize,
    module_name: &str,
    base_offset: u64,
    offsets: &[u64],
) -> Option<u64> {
    let module = modules
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(module_name))?;
    let mut cur = module.base_addr.checked_add(base_offset)?;
    if offsets.is_empty() {
        return Some(cur);
    }
    for &off in offsets {
        let ptr_val = read_pointer_value(pid, cur, ptr_size)?;
        if ptr_val < 0x10000 {
            return None;
        }
        cur = ptr_val.checked_add(off)?;
    }
    Some(cur)
}

/// Pure helper for matching sorted mid-level pointers against static pointers (unit-testable).
pub fn match_level2_pointers(
    static_ptrs: &[(usize, u64, u64)], // (module_idx, base_offset, ptr_value)
    mid_ptrs_sorted: &[(u64, u64)],    // sorted by (mid_addr, off2)
    max_offset: u64,
    max_results: usize,
) -> Vec<(usize, u64, u64, u64)> {
    let mut found = Vec::new();
    if mid_ptrs_sorted.is_empty() || max_results == 0 {
        return found;
    }
    for &(mod_idx, base_off, q) in static_ptrs {
        if found.len() >= max_results {
            break;
        }
        let start = mid_ptrs_sorted.partition_point(|&(addr, _)| addr < q);
        let limit = q.saturating_add(max_offset);
        for &(mid_addr, off2) in &mid_ptrs_sorted[start..] {
            if mid_addr > limit {
                break;
            }
            found.push((mod_idx, base_off, mid_addr - q, off2));
            if found.len() >= max_results {
                break;
            }
        }
    }
    found
}

/// Scans static game modules for 1-level and optional 2-level pointer chains pointing to `target_addr`.
pub fn scan_pointers_for_target(
    pid: u32,
    target_addr: u64,
    max_offset: u64,
    max_depth: usize,
) -> Result<Vec<PointerChainResult>, String> {
    const MAX_RESULTS: usize = 1500;
    let max_off = max_offset.clamp(0x10, 0x10000);
    let depth = max_depth.clamp(1, 2);

    let modules = list_process_modules(pid)?;
    if modules.is_empty() {
        return Err("Tidak dapat membaca daftar modul dari proses target.".to_string());
    }
    let ptr_size = detect_pointer_size(pid);

    // Prioritize non-Windows game modules (exe, UnityPlayer.dll, GameAssembly.dll, mono, etc.)
    let game_modules: Vec<&ProcessModuleInfo> = {
        let non_sys: Vec<&ProcessModuleInfo> = modules.iter().filter(|m| !m.is_system).collect();
        if non_sys.is_empty() {
            modules.iter().take(12).collect()
        } else {
            non_sys
        }
    };

    let mut results = Vec::new();
    let mut static_ptrs: Vec<(usize, u64, u64)> = Vec::new();

    // Pass 1: Scan static module memory for Level-1 hits & collect valid static pointers for Level-2
    for (mod_idx, m) in game_modules.iter().enumerate() {
        let mod_regions = read_module_pointer_regions(pid, m.base_addr, m.size);
        for (region_base, buf) in mod_regions {
            let mut i = 0usize;
            while i + ptr_size <= buf.len() {
                let p = decode_ptr(&buf[i..i + ptr_size], ptr_size);
                if p >= 0x10000 && p < 0x7FFF_FFFF_0000 {
                    let slot_addr = region_base + i as u64;
                    let base_off = slot_addr.saturating_sub(m.base_addr);

                    if p <= target_addr && target_addr - p <= max_off {
                        let off1 = target_addr - p;
                        if results.len() < MAX_RESULTS {
                            results.push(PointerChainResult {
                                module_name: m.name.clone(),
                                base_offset: base_off,
                                offsets: vec![off1],
                                resolved_address: format!("0x{target_addr:X}"),
                                display_chain: format_pointer_chain(&m.name, base_off, &[off1]),
                            });
                        }
                    } else if depth >= 2 && static_ptrs.len() < 400_000 {
                        static_ptrs.push((mod_idx, base_off, p));
                    }
                }
                i += ptr_size;
            }
        }
    }

    // Pass 2: 2-Level Pointer Scan (static module -> heap pointer -> target_addr)
    if depth >= 2 && results.len() < MAX_RESULTS && !static_ptrs.is_empty() {
        let mut mid_ptrs = collect_mid_pointers(pid, target_addr, max_off, ptr_size);
        mid_ptrs.sort_unstable_by_key(|&(addr, _)| addr);

        let remaining = MAX_RESULTS - results.len();
        let l2 = match_level2_pointers(&static_ptrs, &mid_ptrs, max_off, remaining);
        for (mod_idx, base_off, off1, off2) in l2 {
            let m = game_modules[mod_idx];
            results.push(PointerChainResult {
                module_name: m.name.clone(),
                base_offset: base_off,
                offsets: vec![off1, off2],
                resolved_address: format!("0x{target_addr:X}"),
                display_chain: format_pointer_chain(&m.name, base_off, &[off1, off2]),
            });
        }
    }

    // Deduplicate identical chains while keeping shortest offset chains first
    results.sort_by(|a, b| {
        a.offsets
            .len()
            .cmp(&b.offsets.len())
            .then_with(|| a.offsets.iter().sum::<u64>().cmp(&b.offsets.iter().sum::<u64>()))
    });
    let mut seen: HashMap<String, bool> = HashMap::new();
    results.retain(|r| seen.insert(r.display_chain.clone(), true).is_none());
    Ok(results)
}

/// Re-evaluates existing candidate pointer chains against a new target address (e.g. after game restart).
pub fn rescan_pointer_chains(
    pid: u32,
    candidates: &[PointerChainResult],
    new_target_addr: u64,
) -> Result<Vec<PointerChainResult>, String> {
    let modules = list_process_modules(pid)?;
    let ptr_size = detect_pointer_size(pid);
    let mut survivors = Vec::new();
    for c in candidates {
        if let Some(resolved) = resolve_pointer_chain(
            pid,
            &modules,
            ptr_size,
            &c.module_name,
            c.base_offset,
            &c.offsets,
        ) {
            if resolved == new_target_addr {
                let mut kept = c.clone();
                kept.resolved_address = format!("0x{resolved:X}");
                survivors.push(kept);
            }
        }
    }
    Ok(survivors)
}

fn decode_ptr(bytes: &[u8], ptr_size: usize) -> u64 {
    if ptr_size == 4 && bytes.len() >= 4 {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as u64
    } else if bytes.len() >= 8 {
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    } else {
        0
    }
}

// ============================================================================
// Windows ToolHelp Module & Memory Helpers
// ============================================================================

#[cfg(windows)]
pub fn list_process_modules(pid: u32) -> Result<Vec<ProcessModuleInfo>, String> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W,
        TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32,
    };

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return Err(format!(
                "Gagal mengambil daftar modul PID {pid} (pastikan game berjalan dan tidak membutuhkan Administrator)."
            ));
        }

        let mut entry: MODULEENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        let mut out = Vec::new();

        if Module32FirstW(snap, &mut entry) != 0 {
            loop {
                let n_end = entry
                    .szModule
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szModule.len());
                let name = String::from_utf16_lossy(&entry.szModule[..n_end]);

                let p_end = entry
                    .szExePath
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExePath.len());
                let path_lower = String::from_utf16_lossy(&entry.szExePath[..p_end]).to_lowercase();
                let is_system = path_lower.contains("\\windows\\system32\\")
                    || path_lower.contains("\\windows\\syswow64\\")
                    || path_lower.contains("\\windows\\winsxs\\");

                if !name.is_empty() && entry.modBaseSize > 0 {
                    out.push(ProcessModuleInfo {
                        name,
                        base_addr: entry.modBaseAddr as u64,
                        size: entry.modBaseSize as u64,
                        is_system,
                    });
                }

                if Module32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        Ok(out)
    }
}

#[cfg(windows)]
pub fn detect_pointer_size(pid: u32) -> usize {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        IsWow64Process, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return 8;
        }
        let mut is_wow64: i32 = 0;
        let ok = IsWow64Process(h, &mut is_wow64);
        CloseHandle(h);
        if ok != 0 && is_wow64 != 0 {
            4
        } else {
            8
        }
    }
}

#[cfg(windows)]
fn read_pointer_value(pid: u32, addr: u64, ptr_size: usize) -> Option<u64> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_VM_READ};

    unsafe {
        let h = OpenProcess(PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u8; 8];
        let mut read = 0usize;
        let ok = ReadProcessMemory(
            h,
            addr as *const c_void,
            buf.as_mut_ptr() as *mut c_void,
            ptr_size,
            &mut read,
        );
        CloseHandle(h);
        if ok != 0 && read == ptr_size {
            Some(decode_ptr(&buf[..ptr_size], ptr_size))
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn read_module_pointer_regions(pid: u32, mod_base: u64, mod_size: u64) -> Vec<(u64, Vec<u8>)> {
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

    const MAX_MOD_READ: usize = 32 * 1024 * 1024;
    let mut regions = Vec::new();
    let mut total_read = 0usize;

    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return regions;
        }
        let mut addr = mod_base as usize;
        let end_addr = (mod_base.saturating_add(mod_size)) as usize;
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let mbi_size = size_of::<MEMORY_BASIC_INFORMATION>();

        while addr < end_addr && total_read < MAX_MOD_READ {
            if VirtualQueryEx(h, addr as *const c_void, &mut mbi, mbi_size) == 0 {
                break;
            }
            let rbase = mbi.BaseAddress as usize;
            let rsize = mbi.RegionSize;
            let next = rbase.saturating_add(rsize);
            if next <= addr {
                break;
            }

            let writable = (mbi.Protect
                & (PAGE_READWRITE
                    | PAGE_WRITECOPY
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY))
                != 0;
            let blocked = (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0;

            if mbi.State == MEM_COMMIT && writable && !blocked {
                let slice_start = rbase.max(mod_base as usize);
                let slice_end = next.min(end_addr);
                let len = slice_end.saturating_sub(slice_start);
                if len > 0 && total_read + len <= MAX_MOD_READ {
                    let mut buf = vec![0u8; len];
                    let mut got = 0usize;
                    let ok = ReadProcessMemory(
                        h,
                        slice_start as *const c_void,
                        buf.as_mut_ptr() as *mut c_void,
                        len,
                        &mut got,
                    );
                    if ok != 0 && got > 0 {
                        buf.truncate(got);
                        total_read += got;
                        regions.push((slice_start as u64, buf));
                    }
                }
            }
            addr = next;
        }
        CloseHandle(h);
    }
    regions
}

#[cfg(windows)]
fn collect_mid_pointers(
    pid: u32,
    target_addr: u64,
    max_off: u64,
    ptr_size: usize,
) -> Vec<(u64, u64)> {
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

    const MAX_MID_PTRS: usize = 120_000;
    const MAX_SCAN_BYTES: usize = 384 * 1024 * 1024;
    const CHUNK_SIZE: usize = 4 * 1024 * 1024;
    let mut out = Vec::new();

    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return out;
        }
        let mut addr: usize = 0x10000;
        let max_addr: usize = 0x7FFF_FFFF_0000;
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let mbi_size = size_of::<MEMORY_BASIC_INFORMATION>();
        let mut buf: Vec<u8> = Vec::new();
        let mut scanned = 0usize;

        while addr < max_addr && out.len() < MAX_MID_PTRS && scanned < MAX_SCAN_BYTES {
            if VirtualQueryEx(h, addr as *const c_void, &mut mbi, mbi_size) == 0 {
                break;
            }
            let rbase = mbi.BaseAddress as usize;
            let rsize = mbi.RegionSize;
            let next = rbase.saturating_add(rsize);
            if next <= addr {
                break;
            }

            let writable = (mbi.Protect
                & (PAGE_READWRITE
                    | PAGE_WRITECOPY
                    | PAGE_EXECUTE_READWRITE
                    | PAGE_EXECUTE_WRITECOPY))
                != 0;
            let blocked = (mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) != 0;

            if mbi.State == MEM_COMMIT && writable && !blocked && rsize > 0 {
                let mut offset = 0usize;
                while offset < rsize && out.len() < MAX_MID_PTRS && scanned < MAX_SCAN_BYTES {
                    let to_read = (rsize - offset).min(CHUNK_SIZE);
                    if buf.len() < to_read {
                        buf.resize(to_read, 0);
                    }
                    let mut got = 0usize;
                    let ok = ReadProcessMemory(
                        h,
                        (rbase + offset) as *const c_void,
                        buf.as_mut_ptr() as *mut c_void,
                        to_read,
                        &mut got,
                    );
                    if ok != 0 && got >= ptr_size {
                        scanned += got;
                        let mut i = 0usize;
                        while i + ptr_size <= got {
                            let p = decode_ptr(&buf[i..i + ptr_size], ptr_size);
                            if p <= target_addr && target_addr - p <= max_off {
                                out.push(((rbase + offset + i) as u64, target_addr - p));
                                if out.len() >= MAX_MID_PTRS {
                                    break;
                                }
                            }
                            i += ptr_size;
                        }
                    }
                    offset += to_read;
                }
            }
            addr = next;
        }
        CloseHandle(h);
    }
    out
}

#[cfg(not(windows))]
pub fn list_process_modules(_pid: u32) -> Result<Vec<ProcessModuleInfo>, String> {
    Err("Pointer Scanner hanya didukung di Windows.".to_string())
}
#[cfg(not(windows))]
pub fn detect_pointer_size(_pid: u32) -> usize {
    8
}
#[cfg(not(windows))]
fn read_pointer_value(_pid: u32, _addr: u64, _ptr_size: usize) -> Option<u64> {
    None
}
#[cfg(not(windows))]
fn read_module_pointer_regions(_pid: u32, _mod_base: u64, _mod_size: u64) -> Vec<(u64, Vec<u8>)> {
    Vec::new()
}
#[cfg(not(windows))]
fn collect_mid_pointers(_pid: u32, _target: u64, _max_off: u64, _ptr_size: usize) -> Vec<(u64, u64)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level2_pointer_matching_and_formatting() {
        // Static pointer at mod 0 + 0x1000 points to 0x200000
        // Mid pointer at 0x200040 points to target - 0x18
        let static_ptrs = vec![(0usize, 0x1000u64, 0x200000u64)];
        let mid_ptrs = vec![(0x190000u64, 0x8u64), (0x200040u64, 0x18u64), (0x300000u64, 0x4u64)];
        let hits = match_level2_pointers(&static_ptrs, &mid_ptrs, 0x100, 10);
        assert_eq!(hits, vec![(0usize, 0x1000u64, 0x40u64, 0x18u64)]);

        let chain = format_pointer_chain("GameAssembly.dll", 0x1000, &[0x40, 0x18]);
        assert_eq!(chain, "GameAssembly.dll+0x1000 → [+0x40, +0x18]");
    }
}
