use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NwPackageInfo {
    pub nw_path: String,
    pub kind: String, // "rpgm_mz" | "rpgm_mv" | "construct" | "nwjs_generic"
    pub title: Option<String>,
    pub package_name: Option<String>,
    pub entry_count: usize,
    pub size_bytes: u64,
    pub has_backup: bool,
    pub is_unpacked: bool,
    pub user_data_dir: Option<String>,
}

/// Finds the primary `.nw` archive in a game folder (`package.nw` first, else largest `*.nw`).
pub fn find_nw_file_in_dir(dir: &Path) -> Option<PathBuf> {
    let pkg = dir.join("package.nw");
    if pkg.is_file() {
        return Some(pkg);
    }
    let mut candidates: Vec<(u64, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("nw") {
                        let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                        candidates.push((sz, p));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.first().map(|(_, p)| p.clone())
}

/// Inspects a `.nw` ZIP archive in milliseconds without extracting its contents.
pub fn inspect_nw_archive(nw_path: &Path) -> Result<NwPackageInfo, String> {
    if !nw_path.is_file() {
        return Err(format!("File .nw tidak ditemukan: {}", nw_path.display()));
    }
    let size_bytes = fs::metadata(nw_path).map(|m| m.len()).unwrap_or(0);
    let file = File::open(nw_path).map_err(|e| format!("Gagal membuka file .nw: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("File .nw bukan arsip ZIP NW.js yang valid: {e}"))?;

    let mut has_rmmz = false;
    let mut has_rmmv = false;
    let mut has_construct = false;
    let mut system_json_entry: Option<String> = None;
    let mut package_json_entry: Option<String> = None;

    let entry_count = archive.len();
    for i in 0..entry_count {
        if let Ok(entry) = archive.by_index(i) {
            let norm = entry.name().replace('\\', "/").to_lowercase();
            let trimmed = norm.trim_start_matches("./");
            if trimmed == "js/rmmz_core.js" || trimmed.ends_with("/js/rmmz_core.js") {
                has_rmmz = true;
            } else if trimmed == "js/rpg_core.js"
                || trimmed == "www/js/rpg_core.js"
                || trimmed.ends_with("/js/rpg_core.js")
            {
                has_rmmv = true;
            } else if trimmed.contains("c2runtime.js")
                || trimmed.contains("c3runtime.js")
                || trimmed.contains("scripts/c3runtime.js")
            {
                has_construct = true;
            }

            if system_json_entry.is_none()
                && (trimmed == "data/system.json"
                    || trimmed == "www/data/system.json"
                    || trimmed.ends_with("/data/system.json"))
            {
                system_json_entry = Some(entry.name().to_string());
            }
            if package_json_entry.is_none()
                && (trimmed == "package.json" || trimmed.ends_with("/package.json"))
            {
                package_json_entry = Some(entry.name().to_string());
            }
        }
    }

    let mut title: Option<String> = None;
    let mut package_name: Option<String> = None;

    if let Some(ref sys_name) = system_json_entry {
        if let Ok(raw) = read_zip_entry_string(&mut archive, sys_name) {
            if let Ok(val) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
                if let Some(t) = val.get("gameTitle").and_then(|v| v.as_str()) {
                    let s = t.trim();
                    if !s.is_empty() {
                        title = Some(s.to_string());
                    }
                }
            }
        }
    }

    if let Some(ref pkg_name) = package_json_entry {
        if let Ok(raw) = read_zip_entry_string(&mut archive, pkg_name) {
            if let Ok(val) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
                if let Some(n) = val.get("name").and_then(|v| v.as_str()) {
                    let s = n.trim();
                    if !s.is_empty() {
                        package_name = Some(s.to_string());
                    }
                }
                if title.is_none() {
                    if let Some(wt) = val
                        .pointer("/window/title")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                    {
                        title = Some(wt.to_string());
                    } else if let Some(ref pn) = package_name {
                        title = Some(pn.clone());
                    }
                }
            }
        }
    }

    let kind = if has_rmmz {
        "rpgm_mz"
    } else if has_rmmv {
        "rpgm_mv"
    } else if has_construct {
        "construct"
    } else {
        "nwjs_generic"
    }
    .to_string();

    let parent = nw_path.parent().unwrap_or_else(|| Path::new("."));
    let bak_path = backup_path_for(nw_path);
    let is_unpacked = parent.join("package.json").is_file()
        || parent.join("www").join("js").join("rpg_core.js").is_file()
        || parent.join("js").join("rmmz_core.js").is_file()
        || parent.join("js").join("rpg_core.js").is_file();

    let user_data_dir = package_name
        .as_deref()
        .and_then(find_nwjs_user_data_dir);

    Ok(NwPackageInfo {
        nw_path: nw_path.to_string_lossy().to_string(),
        kind,
        title,
        package_name,
        entry_count,
        size_bytes,
        has_backup: bak_path.is_file(),
        is_unpacked,
        user_data_dir,
    })
}

/// Checks a game directory for either an active `.nw` archive or an already-backed-up `.nw.rinigtool.bak`.
pub fn inspect_nw_in_dir(dir: &Path) -> Option<NwPackageInfo> {
    if let Some(nw) = find_nw_file_in_dir(dir) {
        if let Ok(info) = inspect_nw_archive(&nw) {
            return Some(info);
        }
    }
    // Check if previously unpacked & backed up (package.nw.rinigtool.bak)
    let bak = dir.join("package.nw.rinigtool.bak");
    if bak.is_file() {
        if let Ok(mut info) = inspect_nw_archive(&bak) {
            info.nw_path = dir.join("package.nw").to_string_lossy().to_string();
            info.has_backup = true;
            info.is_unpacked = true;
            return Some(info);
        }
    }
    None
}

/// Reads a JSON data file (e.g. `Items.json`, `System.json`) directly from inside a `.nw` archive
/// without needing to unpack the entire game.
pub fn read_rpgm_json_from_nw(install_dir: &Path, file_name: &str) -> Option<String> {
    let nw = find_nw_file_in_dir(install_dir)?;
    let file = File::open(&nw).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    let target_lower = format!("/data/{}", file_name.to_lowercase());
    let direct_lower = format!("data/{}", file_name.to_lowercase());

    let mut matched_name: Option<String> = None;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let norm = entry.name().replace('\\', "/").to_lowercase();
            let trimmed = norm.trim_start_matches("./");
            if trimmed == direct_lower || trimmed.ends_with(&target_lower) {
                matched_name = Some(entry.name().to_string());
                break;
            }
        }
    }
    let name = matched_name?;
    read_zip_entry_string(&mut archive, &name).ok()
}

/// Non-destructively unpacks `package.nw` into the game folder:
/// 1. Extracts all entries cleanly (with Zip Slip path protection).
/// 2. Moves the original `.nw` archive to `<name>.nw.rinigtool.bak` so NW.js loads the unpacked files
///    and users can 1-click restore the original `.nw` anytime.
pub fn unpack_nw_in_dir(dir: &Path) -> Result<NwPackageInfo, String> {
    let nw_path = find_nw_file_in_dir(dir)
        .ok_or_else(|| format!("Tidak ditemukan file .nw di folder {}", dir.display()))?;
    let mut info = inspect_nw_archive(&nw_path)?;

    let file = File::open(&nw_path).map_err(|e| format!("Gagal membuka file .nw: {e}"))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Arsip .nw korup/tidak valid: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Gagal membaca entri ZIP #{i}: {e}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue; // Skip unsafe paths (Zip Slip protection)
        };
        let out_path = dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = File::create(&out_path)
                .map_err(|e| format!("Gagal mengekstrak {}: {e}", out_path.display()))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Gagal menulis {}: {e}", out_path.display()))?;
        }
    }
    drop(archive);

    // Move original .nw to .bak so NW.js runs the extracted loose files instead of the packed archive
    let bak_path = backup_path_for(&nw_path);
    if !bak_path.exists() {
        fs::rename(&nw_path, &bak_path)
            .map_err(|e| format!("Gagal memindahkan arsip asli ke backup .bak: {e}"))?;
    } else {
        let _ = fs::remove_file(&nw_path);
    }

    info.has_backup = true;
    info.is_unpacked = true;
    Ok(info)
}

/// Restores `<name>.nw.rinigtool.bak` back to `<name>.nw`.
pub fn restore_nw_backup(dir: &Path) -> Result<NwPackageInfo, String> {
    let mut bak_found: Option<PathBuf> = None;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                let name = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if name.ends_with(".nw.rinigtool.bak") {
                    bak_found = Some(p);
                    break;
                }
            }
        }
    }
    let bak_path = bak_found.ok_or("Tidak ditemukan backup .nw.rinigtool.bak di folder ini.")?;
    let bak_name = bak_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let orig_name = bak_name
        .strip_suffix(".rinigtool.bak")
        .unwrap_or("package.nw");
    let orig_path = dir.join(orig_name);

    fs::rename(&bak_path, &orig_path)
        .map_err(|e| format!("Gagal mengembalikan backup .nw: {e}"))?;

    inspect_nw_archive(&orig_path)
}

pub fn find_nwjs_user_data_dir(package_name: &str) -> Option<String> {
    let local_app = std::env::var("LOCALAPPDATA").ok()?;
    let cand = PathBuf::from(local_app)
        .join(package_name)
        .join("User Data")
        .join("Default");
    if cand.is_dir() {
        Some(cand.to_string_lossy().to_string())
    } else {
        None
    }
}

fn backup_path_for(nw_path: &Path) -> PathBuf {
    let name = nw_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "package.nw".to_string());
    nw_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{name}.rinigtool.bak"))
}

fn read_zip_entry_string(archive: &mut ZipArchive<File>, name: &str) -> Result<String, String> {
    let mut entry = archive.by_name(name).map_err(|e| e.to_string())?;
    let mut buf = String::new();
    entry.read_to_string(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn inspect_read_unpack_and_restore_synthetic_nw() {
        let tmp = std::env::temp_dir().join(format!("rinig_nw_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&tmp).unwrap();
        let nw_file = tmp.join("package.nw");

        {
            let f = File::create(&nw_file).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("package.json", opts).unwrap();
            zw.write_all(br#"{"name":"my-nw-rpg","main":"index.html"}"#)
                .unwrap();
            zw.start_file("www/js/rpg_core.js", opts).unwrap();
            zw.write_all(b"// core").unwrap();
            zw.start_file("www/data/System.json", opts).unwrap();
            zw.write_all(br#"{"gameTitle":"Packed MV Quest"}"#)
                .unwrap();
            zw.start_file("www/data/Items.json", opts).unwrap();
            zw.write_all(br#"[null,{"id":1,"name":"Elixir"}]"#)
                .unwrap();
            zw.finish().unwrap();
        }

        let info = inspect_nw_archive(&nw_file).unwrap();
        assert_eq!(info.kind, "rpgm_mv");
        assert_eq!(info.title.as_deref(), Some("Packed MV Quest"));
        assert_eq!(info.package_name.as_deref(), Some("my-nw-rpg"));
        assert!(!info.has_backup);

        let items_json = read_rpgm_json_from_nw(&tmp, "Items.json").unwrap();
        assert!(items_json.contains("Elixir"));

        let unpacked = unpack_nw_in_dir(&tmp).unwrap();
        assert!(unpacked.has_backup);
        assert!(unpacked.is_unpacked);
        assert!(tmp.join("www").join("js").join("rpg_core.js").is_file());
        assert!(!nw_file.exists());
        assert!(tmp.join("package.nw.rinigtool.bak").is_file());

        let restored = restore_nw_backup(&tmp).unwrap();
        assert!(nw_file.is_file());
        assert!(!restored.has_backup);

        let _ = fs::remove_dir_all(&tmp);
    }
}
