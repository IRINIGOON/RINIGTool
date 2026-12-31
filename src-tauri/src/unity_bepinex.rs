use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BepInExPluginEntry {
    pub file_name: String,
    pub path: String,
    pub enabled: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BepInExStatus {
    pub install_dir: String,
    pub backend: String, // "Mono" | "IL2CPP" | "Unknown"
    pub arch: String,    // "x64" | "x86"
    pub bepinex_installed: bool,
    pub installed_version: Option<String>,
    pub unity_explorer_installed: bool,
    pub plugins_dir: String,
    pub plugins: Vec<BepInExPluginEntry>,
    pub log_tail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BepInExManifest {
    version: String,
    backend: String,
    arch: String,
    files: Vec<String>,
}

const MANIFEST_NAME: &str = ".rinigtool-bepinex-manifest.json";

pub fn inspect_bepinex(install_dir: &Path) -> Result<BepInExStatus, String> {
    if !install_dir.exists() || !install_dir.is_dir() {
        return Err(format!("Folder game tidak ditemukan: {}", install_dir.display()));
    }

    let backend = detect_unity_backend(install_dir);
    let arch = detect_game_pe_arch(install_dir);
    let bepinex_dir = install_dir.join("BepInEx");
    let bepinex_installed = bepinex_dir.join("core").is_dir() || bepinex_dir.is_dir();

    let manifest_path = install_dir.join(MANIFEST_NAME);
    let installed_version = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str::<BepInExManifest>(&s).ok())
        .map(|m| m.version);

    let plugins_dir = bepinex_dir.join("plugins");
    let disabled_dir = bepinex_dir.join("plugins_disabled");

    let mut plugins = Vec::new();
    let mut unity_explorer_installed = false;

    collect_plugins(&plugins_dir, true, &mut plugins, &mut unity_explorer_installed);
    collect_plugins(&disabled_dir, false, &mut plugins, &mut unity_explorer_installed);
    plugins.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()));

    let log_path = bepinex_dir.join("LogOutput.log");
    let log_tail = fs::read_to_string(&log_path).ok().map(|s| {
        let lines: Vec<&str> = s.lines().collect();
        let start = lines.len().saturating_sub(40);
        lines[start..].join("\n")
    });

    Ok(BepInExStatus {
        install_dir: install_dir.to_string_lossy().to_string(),
        backend,
        arch,
        bepinex_installed,
        installed_version,
        unity_explorer_installed,
        plugins_dir: plugins_dir.to_string_lossy().to_string(),
        plugins,
        log_tail,
    })
}

pub fn install_bepinex(install_dir: &Path) -> Result<BepInExStatus, String> {
    let backend = detect_unity_backend(install_dir);
    let arch = detect_game_pe_arch(install_dir);

    let (download_url, version_label) = resolve_bepinex_release_url(&backend, &arch)?;
    let zip_bytes = download_bytes(&download_url)?;
    let extracted_files = extract_zip_safely(&zip_bytes, install_dir)?;

    // Ensure plugins folder exists immediately
    let _ = fs::create_dir_all(install_dir.join("BepInEx").join("plugins"));

    let manifest = BepInExManifest {
        version: version_label,
        backend,
        arch,
        files: extracted_files,
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    let _ = fs::write(install_dir.join(MANIFEST_NAME), manifest_json);

    inspect_bepinex(install_dir)
}

pub fn uninstall_bepinex(install_dir: &Path) -> Result<BepInExStatus, String> {
    let manifest_path = install_dir.join(MANIFEST_NAME);
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(m) = serde_json::from_str::<BepInExManifest>(&raw) {
            for rel in &m.files {
                let p = install_dir.join(rel);
                if p.is_file() {
                    let _ = fs::remove_file(&p);
                }
            }
        }
        let _ = fs::remove_file(&manifest_path);
    }

    // Also clean known BepInEx root artifacts safely
    for root_file in ["winhttp.dll", "doorstop_config.ini", ".doorstop_version", "changelog.txt"] {
        let p = install_dir.join(root_file);
        if p.is_file() {
            let _ = fs::remove_file(&p);
        }
    }
    let bep_dir = install_dir.join("BepInEx");
    if bep_dir.is_dir() {
        let _ = fs::remove_dir_all(&bep_dir);
    }

    inspect_bepinex(install_dir)
}

pub fn install_unity_explorer(install_dir: &Path) -> Result<BepInExStatus, String> {
    let backend = detect_unity_backend(install_dir);
    let bep_dir = install_dir.join("BepInEx");
    if !bep_dir.is_dir() {
        return Err("Pasang BepInEx terlebih dahulu sebelum memasang UnityExplorer.".to_string());
    }
    let plugins_dir = bep_dir.join("plugins");
    fs::create_dir_all(&plugins_dir).map_err(|e| e.to_string())?;

    let download_url = resolve_unity_explorer_url(&backend)?;
    let zip_bytes = download_bytes(&download_url)?;

    // Extract into BepInEx/plugins/UnityExplorer (flattening inner plugins/ prefix if present)
    let target_dir = plugins_dir.join("UnityExplorer");
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|e| format!("Archive UnityExplorer tidak valid: {e}"))?;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = file.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        if file.is_dir() {
            continue;
        }
        // Strip leading "plugins/" if zip wraps everything under plugins/
        let rel = enclosed
            .strip_prefix("plugins")
            .unwrap_or(&enclosed)
            .to_path_buf();
        let out_path = target_dir.join(&rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out_file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut file, &mut out_file).map_err(|e| e.to_string())?;
    }

    inspect_bepinex(install_dir)
}

pub fn toggle_plugin(
    install_dir: &Path,
    file_name: &str,
    enable: bool,
) -> Result<BepInExStatus, String> {
    let bep_dir = install_dir.join("BepInEx");
    let plugins_dir = bep_dir.join("plugins");
    let disabled_dir = bep_dir.join("plugins_disabled");
    fs::create_dir_all(&plugins_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&disabled_dir).map_err(|e| e.to_string())?;

    let safe_name = Path::new(file_name)
        .file_name()
        .ok_or("Nama file plugin tidak valid")?;

    let (src_root, dst_root) = if enable {
        (&disabled_dir, &plugins_dir)
    } else {
        (&plugins_dir, &disabled_dir)
    };

    // 1. Direct top-level plugin DLL (e.g., BepInEx/plugins/MyMod.dll)
    let direct_src = src_root.join(safe_name);
    if direct_src.exists() {
        let direct_dst = dst_root.join(safe_name);
        fs::rename(&direct_src, &direct_dst)
            .map_err(|e| format!("Gagal memindahkan plugin: {e}"))?;
        return inspect_bepinex(install_dir);
    }

    // 2. Subfolder plugin (e.g., BepInEx/plugins/UnityExplorer/UnityExplorer.BIE5.Mono.dll)
    // Move the entire top-level plugin subfolder so all companion DLLs move together cleanly.
    for entry in walkdir::WalkDir::new(src_root)
        .max_depth(3)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file() && entry.path().file_name() == Some(safe_name) {
            if let Ok(rel) = entry.path().strip_prefix(src_root) {
                if let Some(first_comp) = rel.components().next() {
                    let folder_name = first_comp.as_os_str();
                    let folder_src = src_root.join(folder_name);
                    let folder_dst = dst_root.join(folder_name);
                    fs::rename(&folder_src, &folder_dst)
                        .map_err(|e| format!("Gagal memindahkan folder plugin: {e}"))?;
                    return inspect_bepinex(install_dir);
                }
            }
        }
    }

    Err(format!("Plugin tidak ditemukan: {}", safe_name.to_string_lossy()))
}

fn collect_plugins(
    dir: &Path,
    enabled: bool,
    out: &mut Vec<BepInExPluginEntry>,
    has_ue: &mut bool,
) {
    if !dir.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(dir).max_depth(3).into_iter().flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let is_dll = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("dll"))
            .unwrap_or(false);
        if !is_dll {
            continue;
        }
        let fname = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if fname.to_lowercase().contains("unityexplorer") {
            *has_ue = true;
        }
        // Only show top-level plugins or UnityExplorer main DLL to keep list clean
        let depth = entry.depth();
        if depth == 1 || fname.to_lowercase().contains("unityexplorer") {
            let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            out.push(BepInExPluginEntry {
                file_name: fname,
                path: p.to_string_lossy().to_string(),
                enabled,
                size_bytes: size,
            });
        }
    }
}

fn detect_unity_backend(install_dir: &Path) -> String {
    if install_dir.join("GameAssembly.dll").exists() {
        return "IL2CPP".to_string();
    }
    if install_dir.join("MonoBleedingEdge").exists() || install_dir.join("Mono").exists() {
        return "Mono".to_string();
    }
    if let Ok(entries) = fs::read_dir(install_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.join("il2cpp_data").exists() {
                    return "IL2CPP".to_string();
                }
                if p.join("Managed").exists() {
                    return "Mono".to_string();
                }
            }
        }
    }
    "Mono".to_string()
}

/// Reads the Windows PE header of the largest non-crash-handler .exe to detect x64 vs x86.
fn detect_game_pe_arch(install_dir: &Path) -> String {
    let mut best_exe: Option<(u64, PathBuf)> = None;
    if let Ok(entries) = fs::read_dir(install_dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("exe"))
                    .unwrap_or(false)
            {
                let lname = p
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if lname.contains("crashhandler") || lname.contains("unins") {
                    continue;
                }
                let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if best_exe.as_ref().map(|(b, _)| sz > *b).unwrap_or(true) {
                    best_exe = Some((sz, p));
                }
            }
        }
    }

    if let Some((_, exe)) = best_exe {
        if let Ok(mut f) = fs::File::open(exe) {
            let mut hdr = [0u8; 4096];
            if let Ok(n) = f.read(&mut hdr) {
                if n >= 64 && &hdr[0..2] == b"MZ" {
                    let pe_off =
                        u32::from_le_bytes([hdr[60], hdr[61], hdr[62], hdr[63]]) as usize;
                    if pe_off + 6 <= n && &hdr[pe_off..pe_off + 4] == b"PE\0\0" {
                        let machine = u16::from_le_bytes([hdr[pe_off + 4], hdr[pe_off + 5]]);
                        return match machine {
                            0x8664 => "x64".to_string(),
                            0x014c => "x86".to_string(),
                            _ => "x64".to_string(),
                        };
                    }
                }
            }
        }
    }
    "x64".to_string()
}

const USER_AGENT: &str = concat!("RINIGTool/", env!("CARGO_PKG_VERSION"));

fn resolve_bepinex_release_url(backend: &str, arch: &str) -> Result<(String, String), String> {
    let resp = ureq::get("https://api.github.com/repos/BepInEx/BepInEx/releases?per_page=15")
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("Gagal menghubungi GitHub BepInEx Releases: {e}"))?;

    let releases: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("Respon GitHub API tidak valid: {e}"))?;

    let arr = releases
        .as_array()
        .ok_or("Format releases GitHub tidak dikenali")?;

    let is_il2cpp = backend.eq_ignore_ascii_case("IL2CPP");
    let arch_lower = arch.to_lowercase();

    for rel in arr {
        let tag = rel
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) else {
            continue;
        };

        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if !name.ends_with(".zip") || url.is_empty() {
                continue;
            }

            if is_il2cpp {
                if name.contains("il2cpp")
                    && name.contains("win")
                    && name.contains(&arch_lower)
                {
                    return Ok((url.to_string(), format!("{tag} (IL2CPP {arch})")));
                }
            } else {
                // Stable BepInEx 5.x for Unity Mono
                let is_v5 = tag.starts_with("v5") || name.contains("_5.");
                let matches_win = name.contains("win")
                    || (!name.contains("unix") && !name.contains("linux") && !name.contains("macos"));
                if is_v5 && matches_win && name.contains(&arch_lower) && !name.contains("il2cpp") {
                    return Ok((url.to_string(), format!("{tag} (Mono {arch})")));
                }
            }
        }
    }

    Err(format!(
        "Tidak menemukan paket rilis BepInEx yang cocok untuk Unity {backend} ({arch})."
    ))
}

fn resolve_unity_explorer_url(backend: &str) -> Result<String, String> {
    let repos = [
        "https://api.github.com/repos/yukieiji/UnityExplorer/releases/latest",
        "https://api.github.com/repos/sinai-dev/UnityExplorer/releases/latest",
    ];
    let is_il2cpp = backend.eq_ignore_ascii_case("IL2CPP");

    for endpoint in repos {
        let Ok(resp) = ureq::get(endpoint)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "application/vnd.github+json")
            .call()
        else {
            continue;
        };
        let Ok(rel) = resp.into_json::<serde_json::Value>() else {
            continue;
        };
        let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) else {
            continue;
        };

        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !name.ends_with(".zip") || !name.contains("bepinex") || url.is_empty() {
                continue;
            }
            if is_il2cpp && name.contains("il2cpp") {
                return Ok(url.to_string());
            }
            if !is_il2cpp && name.contains("mono") {
                return Ok(url.to_string());
            }
        }
    }

    Err(format!(
        "Tidak menemukan rilis UnityExplorer yang cocok untuk Unity {backend}."
    ))
}

fn download_bytes(url: &str) -> Result<Vec<u8>, String> {
    let resp = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("Gagal mengunduh {url}: {e}"))?;
    let mut bytes = Vec::new();
    resp.into_reader()
        .take(150 * 1024 * 1024) // 150 MB safety cap
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Gagal membaca unduhan: {e}"))?;
    Ok(bytes)
}

fn extract_zip_safely(zip_bytes: &[u8], dest_dir: &Path) -> Result<Vec<String>, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive =
        zip::ZipArchive::new(reader).map_err(|e| format!("File ZIP tidak valid: {e}"))?;
    let mut extracted = Vec::new();

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel_path) = file.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(&rel_path);
        if file.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out_file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut out_file).map_err(|e| e.to_string())?;
            extracted.push(rel_path.to_string_lossy().to_string());
        }
    }
    Ok(extracted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_top_level_and_subfolder_plugins() {
        let tmp = std::env::temp_dir().join(format!("rinig_bep_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let plugins_dir = tmp.join("BepInEx").join("plugins");
        let ue_dir = plugins_dir.join("UnityExplorer");
        fs::create_dir_all(&ue_dir).unwrap();
        fs::write(plugins_dir.join("SimpleMod.dll"), b"mod").unwrap();
        fs::write(ue_dir.join("UnityExplorer.BIE5.Mono.dll"), b"ue").unwrap();

        // Disable both top-level and subfolder plugin
        let st1 = toggle_plugin(&tmp, "SimpleMod.dll", false).unwrap();
        assert!(st1.plugins.iter().any(|p| p.file_name == "SimpleMod.dll" && !p.enabled));

        let st2 = toggle_plugin(&tmp, "UnityExplorer.BIE5.Mono.dll", false).unwrap();
        assert!(st2
            .plugins
            .iter()
            .any(|p| p.file_name == "UnityExplorer.BIE5.Mono.dll" && !p.enabled));

        // Re-enable UnityExplorer
        let st3 = toggle_plugin(&tmp, "UnityExplorer.BIE5.Mono.dll", true).unwrap();
        assert!(st3
            .plugins
            .iter()
            .any(|p| p.file_name == "UnityExplorer.BIE5.Mono.dll" && p.enabled));

        let _ = fs::remove_dir_all(&tmp);
    }
}
