use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::engine_detector::{collect_save_files_recursive, SaveFileCandidate};
use crate::paths::PortablePaths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GodotConfigEntry {
    pub section: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GodotConfigView {
    pub path: String,
    pub entries: Vec<GodotConfigEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GodotProjectSaves {
    pub project_name: String,
    pub dir: String,
    pub files: Vec<SaveFileCandidate>,
}

/// Discovers Godot save folders under `%APPDATA%\Godot\app_userdata\`
pub fn discover_godot_userdata(game_name_hint: Option<&str>) -> Vec<GodotProjectSaves> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let root = PathBuf::from(appdata).join("Godot").join("app_userdata");
    if !root.is_dir() {
        return Vec::new();
    }

    let hint_lower = game_name_hint.map(|s| s.to_lowercase());
    let mut out = Vec::new();

    if let Ok(entries) = fs::read_dir(&root) {
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let pname = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let files = collect_save_files_recursive(
                &p,
                &["cfg", "save", "sav", "json", "ini", "tres", "dat"],
                2,
            );
            if !files.is_empty() {
                out.push(GodotProjectSaves {
                    project_name: pname,
                    dir: p.to_string_lossy().to_string(),
                    files,
                });
            }
        }
    }

    // Prioritize matching project name if hint provided
    if let Some(ref h) = hint_lower {
        out.sort_by(|a, b| {
            let am = a.project_name.to_lowercase().contains(h)
                || h.contains(&a.project_name.to_lowercase());
            let bm = b.project_name.to_lowercase().contains(h)
                || h.contains(&b.project_name.to_lowercase());
            bm.cmp(&am).then_with(|| a.project_name.cmp(&b.project_name))
        });
    }

    out
}

pub fn load_godot_config(path: &Path) -> Result<GodotConfigView, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Gagal membaca file Godot ConfigFile: {e}"))?;

    let mut entries = Vec::new();
    let mut current_section = "default".to_string();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
            current_section = trimmed[1..trimmed.len() - 1].trim().to_string();
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            entries.push(GodotConfigEntry {
                section: current_section.clone(),
                key: k.trim().to_string(),
                value: v.trim().to_string(),
            });
        }
    }

    Ok(GodotConfigView {
        path: path.to_string_lossy().to_string(),
        entries,
    })
}

pub fn save_godot_config(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    entries: &[GodotConfigEntry],
) -> Result<BackupRecord, String> {
    // Group by section preserving order
    let mut section_order: Vec<String> = Vec::new();
    for e in entries {
        if !section_order.contains(&e.section) {
            section_order.push(e.section.clone());
        }
    }

    let mut out = String::new();
    for (idx, sec) in section_order.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&format!("[{sec}]\n\n"));
        for e in entries.iter().filter(|x| &x.section == sec) {
            out.push_str(&format!("{}={}\n", e.key, e.value));
        }
    }

    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        "Auto-backup sebelum edit Godot ConfigFile",
        "auto",
    )?;

    fs::write(save_path, out).map_err(|e| format!("Gagal menyimpan Godot ConfigFile: {e}"))?;
    Ok(backup_rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_godot_cfg_lines() {
        let tmp = std::env::temp_dir().join("rinig_test_godot.cfg");
        fs::write(
            &tmp,
            "[player]\n\ngold=1200\nname=\"Rini\"\npos=Vector2(10, 20)\n\n[settings]\nfullscreen=true\n",
        )
        .unwrap();
        let view = load_godot_config(&tmp).expect("load cfg ok");
        let _ = fs::remove_file(&tmp);
        assert_eq!(view.entries.len(), 4);
        assert_eq!(view.entries[0].section, "player");
        assert_eq!(view.entries[0].key, "gold");
        assert_eq!(view.entries[0].value, "1200");
        assert_eq!(view.entries[3].section, "settings");
    }
}
