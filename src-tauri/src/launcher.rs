use crate::db::Database;
use crate::nw_package;
use crate::paths::PortablePaths;
use crate::rpgm_bridge::{self, RpgmBridgeServer};
use crate::unity_bridge::{self, UnityBridgeServer};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocaleEmulatorStatus {
    pub detected_path: Option<String>,
    pub source: String, // "custom" | "auto" | "not_found"
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartLaunchResult {
    pub launched: bool,
    pub spawned_pid: Option<u32>,
    pub process_name: Option<String>,
    pub used_locale_emulator: bool,
    pub bridge_installed: bool,
    pub recommended_cheat_tab: Option<String>, // "rpgm" | "memory"
    pub message: String,
}

const LEPROC_SETTING_KEY: &str = "locale_emulator_path";

pub fn detect_locale_emulator(paths: &PortablePaths, db: &Database) -> LocaleEmulatorStatus {
    // 1. Check user-saved custom path first
    if let Ok(Some(saved)) = db.get_setting(LEPROC_SETTING_KEY) {
        let p = PathBuf::from(&saved);
        if p.is_file() {
            return LocaleEmulatorStatus {
                detected_path: Some(saved),
                source: "custom".to_string(),
            };
        }
    }

    // 2. Auto-detect LEProc.exe across standard portable & Windows system paths
    let mut candidates: Vec<PathBuf> = vec![
        paths.root_data.join("LocaleEmulator").join("LEProc.exe"),
        PathBuf::from(r"C:\Program Files\Locale Emulator\LEProc.exe"),
        PathBuf::from(r"C:\Program Files (x86)\Locale Emulator\LEProc.exe"),
    ];

    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local_app).join("Locale Emulator").join("LEProc.exe"));
    }
    if let Ok(user_prof) = std::env::var("USERPROFILE") {
        candidates.push(
            PathBuf::from(&user_prof)
                .join("Downloads")
                .join("Locale.Emulator")
                .join("LEProc.exe"),
        );
    }

    for cand in candidates {
        if cand.is_file() {
            return LocaleEmulatorStatus {
                detected_path: Some(cand.to_string_lossy().to_string()),
                source: "auto".to_string(),
            };
        }
    }

    LocaleEmulatorStatus {
        detected_path: None,
        source: "not_found".to_string(),
    }
}

pub fn set_locale_emulator_path(
    paths: &PortablePaths,
    db: &Database,
    path_str: &str,
) -> Result<LocaleEmulatorStatus, String> {
    let trimmed = path_str.trim();
    if trimmed.is_empty() {
        db.set_setting(LEPROC_SETTING_KEY, "")?;
        return Ok(detect_locale_emulator(paths, db));
    }
    let p = Path::new(trimmed);
    if !p.is_file() {
        return Err(format!("File LEProc.exe tidak ditemukan di: {trimmed}"));
    }
    db.set_setting(LEPROC_SETTING_KEY, trimmed)?;
    Ok(LocaleEmulatorStatus {
        detected_path: Some(trimmed.to_string()),
        source: "custom".to_string(),
    })
}

pub fn launch_game_smart(
    paths: &PortablePaths,
    db: &Database,
    bridge: &RpgmBridgeServer,
    unity_bridge: &UnityBridgeServer,
    game_id: &str,
    with_live_cheat: bool,
) -> Result<SmartLaunchResult, String> {
    let game = db
        .get_game(game_id)?
        .ok_or_else(|| format!("Game ID tidak ditemukan: {game_id}"))?;

    let exe_str = game
        .exe_path
        .clone()
        .ok_or("Executable game tidak terdeteksi untuk game ini.")?;
    let exe_path = Path::new(&exe_str);
    if !exe_path.is_file() {
        return Err(format!("File executable tidak ditemukan: {exe_str}"));
    }

    let is_rpgm_mv_mz =
        game.engine == "RPG Maker MV" || game.engine == "RPG Maker MZ";
    let is_unity = game.engine.to_lowercase().contains("unity");

    let mut bridge_installed = false;
    let mut unity_bridge_active = false;
    let mut recommended_cheat_tab: Option<String> = None;

    if with_live_cheat {
        if is_rpgm_mv_mz {
            let inst_dir = Path::new(&game.install_dir);
            let has_loose_plugins = inst_dir.join("www").join("js").join("plugins.js").exists()
                || inst_dir.join("js").join("plugins.js").exists()
                || inst_dir.join("bin").join("www").join("js").join("plugins.js").exists()
                || inst_dir.join("bin").join("js").join("plugins.js").exists();
            // If RPGM MV/MZ is still packed inside package.nw, unpack non-destructively (with .bak) first
            if !has_loose_plugins && nw_package::find_nw_file_in_dir(inst_dir).is_some() {
                nw_package::unpack_nw_in_dir(inst_dir)?;
            }
            rpgm_bridge::install_bridge_plugin(inst_dir, bridge.port())?;
            bridge_installed = true;
            recommended_cheat_tab = Some("rpgm".to_string());
        } else if is_unity {
            let inst_dir = Path::new(&game.install_dir);
            if let Ok(st) = unity_bridge::check_unity_bridge_install(inst_dir) {
                if st.bepinex_installed {
                    let _ = unity_bridge.ensure_started();
                    if unity_bridge::install_unity_bridge(inst_dir).is_ok() {
                        bridge_installed = true;
                        unity_bridge_active = true;
                        recommended_cheat_tab = Some("unity".to_string());
                    }
                }
            }
            if recommended_cheat_tab.is_none() {
                recommended_cheat_tab = Some("memory".to_string());
            }
        } else {
            recommended_cheat_tab = Some("memory".to_string());
        }
    }

    let mut parsed_args = split_launch_args(&game.launch_args);
    // If launching nw.exe with a standalone non-package.nw archive (e.g. Game.nw) and no custom args, pass it automatically
    if parsed_args.is_empty() {
        let inst_dir = Path::new(&game.install_dir);
        if let Some(nw_file) = nw_package::find_nw_file_in_dir(inst_dir) {
            let nw_name = nw_file
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if nw_name != "package.nw" && !inst_dir.join("package.json").is_file() {
                parsed_args.push(nw_file.to_string_lossy().to_string());
            }
        }
    }
    let mut used_le = false;
    let mut spawned_pid: Option<u32> = None;
    let is_bakin = game.engine == "RPG Developer Bakin";
    let mut process_name = exe_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string());

    if game.use_locale_emulator {
        let le_status = detect_locale_emulator(paths, db);
        let le_exe = le_status.detected_path.ok_or(
            "Locale Emulator aktif untuk game ini, tapi LEProc.exe belum ditemukan. Pilih path LEProc.exe di bagian atas Game Manager.",
        )?;

        let mut cmd = Command::new(&le_exe);
        if let Some(parent) = exe_path.parent() {
            cmd.current_dir(parent);
        }
        if !game.locale_profile.trim().is_empty() {
            cmd.arg("-runas").arg(game.locale_profile.trim());
        } else {
            cmd.arg("-run");
        }
        cmd.arg(exe_path);
        for a in &parsed_args {
            cmd.arg(a);
        }
        let _child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan via Locale Emulator: {e}"))?;
        used_le = true;
    } else {
        let mut cmd = Command::new(exe_path);
        if let Some(parent) = exe_path.parent() {
            cmd.current_dir(parent);
        }
        for a in &parsed_args {
            cmd.arg(a);
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan game: {e}"))?;
        spawned_pid = Some(child.id());
    }

    // RPG Developer Bakin's root .exe is a thin launcher that spawns data/bakinplayer.exe and exits.
    // Redirect Memory Scanner target to bakinplayer.exe so the user attaches to the actual game process!
    if is_bakin && with_live_cheat {
        let inst_dir = Path::new(&game.install_dir);
        if inst_dir.join("data").join("bakinplayer.exe").is_file()
            || inst_dir.join("bakinplayer.exe").is_file()
        {
            spawned_pid = None;
            process_name = Some("bakinplayer.exe".to_string());
        }
    }

    let _ = db.mark_last_played(&game.id);

    let msg = match (with_live_cheat, bridge_installed, unity_bridge_active, used_le, is_bakin) {
        (true, true, true, _, _) => format!(
            "{} dijalankan dengan Unity Live Bridge (BepInEx)! Gunakan Speedhack & Auto-Scan Gold/Stats live.",
            game.name
        ),
        (true, true, false, true, _) => format!(
            "{} dijalankan dengan RPGM Live Bridge + Locale Emulator!",
            game.name
        ),
        (true, true, false, false, _) => format!(
            "{} dijalankan dengan RPGM Live Bridge! Langsung edit Gold, Item, & Stats saat game terbuka.",
            game.name
        ),
        (true, false, _, _, true) => format!(
            "{} (RPG Developer Bakin) dijalankan — Memory Scanner difilter ke proses bakinplayer.exe. Klik Refresh lalu Attach setelah jendela game muncul.",
            game.name
        ),
        (true, false, _, true, false) => format!(
            "{} dijalankan via Locale Emulator — arahkan Memory Scanner ke prosesnya.",
            game.name
        ),
        (true, false, _, false, false) => format!(
            "{} dijalankan — Memory Scanner otomatis terhubung ke prosesnya!",
            game.name
        ),
        (false, _, _, true, _) => format!("{} dijalankan via Locale Emulator.", game.name),
        (false, _, _, false, _) => format!("Menjalankan {}...", game.name),
    };

    Ok(SmartLaunchResult {
        launched: true,
        spawned_pid,
        process_name,
        used_locale_emulator: used_le,
        bridge_installed,
        recommended_cheat_tab,
        message: msg,
    })
}

fn split_launch_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_quoted_and_plain_args() {
        let parsed = split_launch_args(r#"-windowed -screen-width 1280 --save="C:\My Games\Slot 1""#);
        assert_eq!(
            parsed,
            vec!["-windowed", "-screen-width", "1280", r#"--save=C:\My Games\Slot 1"#]
        );
    }
}
