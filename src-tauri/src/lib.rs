mod backup;
mod db;
mod engine_detector;
mod engine_live_finder;
mod launcher;
mod lzstring;
mod memory_scanner;
mod nw_package;
mod paths;
mod pointer_scanner;
mod rpgm_bridge;
mod save_godot;
mod save_gvas;
mod save_rgss;
mod save_rpgm;
mod save_unity;
mod save_universal;
mod save_wolf;
mod unity_bepinex;
mod unity_bridge;

use chrono::Utc;
use db::{BackupRecord, Database, GameRecord};
use engine_detector::{DetectedEngine, SaveFileCandidate};
use engine_live_finder::{AutoLocateResponse, RgssProcessInfo, WolfBasicDataReport};
use launcher::{LocaleEmulatorStatus, SmartLaunchResult};
use memory_scanner::{
    CheatTableFile, HotkeyConfig, MemoryScanner, MemoryScannerStateSnapshot, ProcessInfo, ScanMode,
    ScanResponse, ValueType, WatchEntry,
};
use nw_package::NwPackageInfo;
use paths::PortablePaths;
use pointer_scanner::PointerChainResult;
use rpgm_bridge::{
    BridgeInstallStatus, RpgmBridgeAction, RpgmBridgeCheats, RpgmBridgeServer, RpgmBridgeStatus,
};
use save_godot::{GodotConfigEntry, GodotConfigView, GodotProjectSaves};
use save_gvas::{GvasPatchEntry, GvasSaveView};
use save_rgss::{RgssSavePatch, RgssSaveView};
use save_rpgm::{DiffEntry, RpgmSavePatch, RpgmSaveView, SaveApplyResult};
use save_unity::{UnityPrefUpdate, UnityPrefsBundle};
use save_universal::UniversalSaveView;
use save_wolf::{WolfIntMatch, WolfPatchEntry, WolfSaveView};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::process::Command;
use tauri::State;
use unity_bepinex::BepInExStatus;
use unity_bridge::{UnityBridgeInstallStatus, UnityBridgeServer, UnityBridgeStatus};
use uuid::Uuid;

pub struct AppState {
    pub paths: PortablePaths,
    pub db: Database,
    pub scanner: MemoryScanner,
    pub rpgm_bridge: RpgmBridgeServer,
    pub unity_bridge: UnityBridgeServer,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    portable_data_dir: String,
    backups_dir: String,
    cheat_tables_dir: String,
    db_path: String,
    rpgm_bridge_port: u16,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DropHandleResult {
    kind: String, // "game" | "save_file"
    game: Option<GameRecord>,
    detected: Option<DetectedEngine>,
    save_path: Option<String>,
}

#[tauri::command]
fn get_app_info(state: State<AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        portable_data_dir: state.paths.root_data.to_string_lossy().to_string(),
        backups_dir: state.paths.backups_dir.to_string_lossy().to_string(),
        cheat_tables_dir: state.paths.cheat_tables_dir.to_string_lossy().to_string(),
        db_path: state.paths.db_file.to_string_lossy().to_string(),
        rpgm_bridge_port: state.rpgm_bridge.port(),
    }
}

/// Smart Drag & Drop handler:
/// - Drops of `game.exe` (or any `.exe`) resolve parent folder -> auto-detect engine & add game
/// - Drops of a folder -> auto-detect engine & add game
/// - Drops of a save file (`.rpgsave`, `.rmmzsave`, `.json`, `.sav`, `.es3`, etc.) -> open directly in Save Editor
#[tauri::command]
fn handle_dropped_path(
    state: State<AppState>,
    dropped_path: String,
) -> Result<DropHandleResult, String> {
    let p = Path::new(&dropped_path);
    if !p.exists() {
        return Err(format!("Path tidak ditemukan: {dropped_path}"));
    }

    if p.is_dir() {
        let (game, detected) = register_game_dir(&state, p, None)?;
        return Ok(DropHandleResult {
            kind: "game".to_string(),
            game: Some(game),
            detected: Some(detected),
            save_path: None,
        });
    }

    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    if ext == "exe" || ext == "bat" || ext == "lnk" || ext == "nw" {
        let parent = p
            .parent()
            .ok_or("Tidak bisa menemukan folder induk dari file game.")?;
        let override_exe = if ext == "exe" {
            Some(dropped_path.clone())
        } else {
            None
        };
        let (game, detected) = register_game_dir(&state, parent, override_exe)?;
        return Ok(DropHandleResult {
            kind: "game".to_string(),
            game: Some(game),
            detected: Some(detected),
            save_path: None,
        });
    }

    // Treat any other file as a save file to open directly in Save Editor
    Ok(DropHandleResult {
        kind: "save_file".to_string(),
        game: None,
        detected: None,
        save_path: Some(dropped_path),
    })
}

fn register_game_dir(
    state: &State<AppState>,
    dir: &Path,
    override_exe: Option<String>,
) -> Result<(GameRecord, DetectedEngine), String> {
    let mut detected = engine_detector::detect_game_in_dir(dir)?;
    if let Some(exe) = override_exe {
        detected.exe_path = Some(exe);
    }
    let now = Utc::now().to_rfc3339();
    let rec = GameRecord {
        id: Uuid::new_v4().to_string(),
        name: detected.name.clone(),
        install_dir: detected.install_dir.clone(),
        exe_path: detected.exe_path.clone(),
        engine: detected.engine.clone(),
        engine_detail: detected.engine_detail.clone(),
        save_dir: detected.save_dir.clone(),
        tags: vec![],
        favorite: false,
        notes: String::new(),
        launch_args: String::new(),
        use_locale_emulator: false,
        locale_profile: String::new(),
        playtime_seconds: 0,
        last_played: None,
        created_at: now.clone(),
        updated_at: now,
    };
    let saved = state.db.upsert_game(&rec)?;
    Ok((saved, detected))
}

#[tauri::command]
fn list_games(state: State<AppState>) -> Result<Vec<GameRecord>, String> {
    state.db.list_games()
}

#[tauri::command]
fn detect_game_folder(folder_path: String) -> Result<DetectedEngine, String> {
    engine_detector::detect_game_in_dir(Path::new(&folder_path))
}

#[tauri::command]
fn add_game_from_folder(
    state: State<AppState>,
    folder_path: String,
) -> Result<(GameRecord, DetectedEngine), String> {
    register_game_dir(&state, Path::new(&folder_path), None)
}

#[tauri::command]
fn scan_and_import_folder(
    state: State<AppState>,
    root_folder: String,
) -> Result<Vec<GameRecord>, String> {
    let found = engine_detector::scan_games_folder(Path::new(&root_folder))?;
    let mut imported = Vec::new();
    for detected in found {
        let now = Utc::now().to_rfc3339();
        let rec = GameRecord {
            id: Uuid::new_v4().to_string(),
            name: detected.name,
            install_dir: detected.install_dir,
            exe_path: detected.exe_path,
            engine: detected.engine,
            engine_detail: detected.engine_detail,
            save_dir: detected.save_dir,
            tags: vec![],
            favorite: false,
            notes: String::new(),
            launch_args: String::new(),
            use_locale_emulator: false,
            locale_profile: String::new(),
            playtime_seconds: 0,
            last_played: None,
            created_at: now.clone(),
            updated_at: now,
        };
        if let Ok(saved) = state.db.upsert_game(&rec) {
            imported.push(saved);
        }
    }
    Ok(imported)
}

#[tauri::command]
fn update_game_meta(
    state: State<AppState>,
    id: String,
    name: Option<String>,
    tags: Option<Vec<String>>,
    favorite: Option<bool>,
    notes: Option<String>,
    save_dir: Option<String>,
    launch_args: Option<String>,
    use_locale_emulator: Option<bool>,
    locale_profile: Option<String>,
) -> Result<(), String> {
    state.db.update_game_meta(
        &id,
        name,
        tags,
        favorite,
        notes,
        save_dir,
        launch_args,
        use_locale_emulator,
        locale_profile,
    )
}

#[tauri::command]
fn detect_locale_emulator(state: State<AppState>) -> LocaleEmulatorStatus {
    launcher::detect_locale_emulator(&state.paths, &state.db)
}

#[tauri::command]
fn set_locale_emulator_path(
    state: State<AppState>,
    path: String,
) -> Result<LocaleEmulatorStatus, String> {
    launcher::set_locale_emulator_path(&state.paths, &state.db, &path)
}

#[tauri::command]
fn launch_game_smart(
    state: State<AppState>,
    game_id: String,
    with_live_cheat: bool,
) -> Result<SmartLaunchResult, String> {
    launcher::launch_game_smart(
        &state.paths,
        &state.db,
        &state.rpgm_bridge,
        &state.unity_bridge,
        &game_id,
        with_live_cheat,
    )
}

#[tauri::command]
fn delete_game(state: State<AppState>, id: String) -> Result<(), String> {
    state.db.delete_game(&id)
}

#[tauri::command]
fn launch_game(exe_path: String) -> Result<(), String> {
    let p = Path::new(&exe_path);
    if !p.exists() {
        return Err(format!("Executable tidak ditemukan: {exe_path}"));
    }
    let mut cmd = Command::new(p);
    if let Some(parent) = p.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map_err(|e| format!("Gagal menjalankan game: {e}"))?;
    Ok(())
}

#[tauri::command]
fn open_in_explorer(target_path: String) -> Result<(), String> {
    let p = Path::new(&target_path);
    let dir = if p.is_file() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    Command::new("explorer")
        .arg(dir)
        .spawn()
        .map_err(|e| format!("Gagal membuka Explorer: {e}"))?;
    Ok(())
}

#[tauri::command]
fn list_save_files_in_dir(dir_path: String) -> Vec<SaveFileCandidate> {
    engine_detector::collect_save_files_recursive(
        Path::new(&dir_path),
        &[
            "rpgsave", "rmmzsave", "json", "es3", "sav", "save", "xml", "ini", "dat", "txt",
            "rvdata2", "rvdata", "rxdata", "lsd",
        ],
        3,
    )
}

// ============================================================================
// Save Editor Commands
// ============================================================================

#[tauri::command]
fn load_rpgm_save(
    save_path: String,
    install_dir: Option<String>,
) -> Result<RpgmSaveView, String> {
    save_rpgm::load_rpgm_save(
        Path::new(&save_path),
        install_dir.as_deref().map(Path::new),
    )
}

#[tauri::command]
fn preview_rpgm_patch(
    state: State<AppState>,
    save_path: String,
    patch: RpgmSavePatch,
) -> Result<Vec<DiffEntry>, String> {
    let (diffs, _) = save_rpgm::preview_and_apply_rpgm_patch(
        &state.paths,
        &state.db,
        Path::new(&save_path),
        None,
        &patch,
        true,
    )?;
    Ok(diffs)
}

#[tauri::command]
fn apply_rpgm_patch(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    patch: RpgmSavePatch,
) -> Result<SaveApplyResult, String> {
    let (diffs, backup_opt) = save_rpgm::preview_and_apply_rpgm_patch(
        &state.paths,
        &state.db,
        Path::new(&save_path),
        game_id,
        &patch,
        false,
    )?;
    let backup = backup_opt.ok_or("Backup tidak dibuat")?;
    Ok(SaveApplyResult { backup, diffs })
}

#[tauri::command]
fn read_unity_prefs(company: String, product: String) -> Result<UnityPrefsBundle, String> {
    save_unity::read_unity_player_prefs(&company, &product)
}

#[tauri::command]
fn write_unity_prefs(
    state: State<AppState>,
    company: String,
    product: String,
    updates: Vec<UnityPrefUpdate>,
) -> Result<String, String> {
    save_unity::write_unity_player_prefs(&state.paths, &company, &product, &updates)
}

#[tauri::command]
fn inspect_universal_save(save_path: String) -> Result<UniversalSaveView, String> {
    save_universal::inspect_universal_save(Path::new(&save_path))
}

#[tauri::command]
fn apply_universal_save(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    codec: String,
    json_content: Option<Value>,
    text_content: Option<String>,
) -> Result<BackupRecord, String> {
    save_universal::save_universal_file(
        &state.paths,
        &state.db,
        Path::new(&save_path),
        game_id,
        &codec,
        json_content,
        text_content,
    )
}

// ============================================================================
// Backup & Snapshot Commands
// ============================================================================

#[tauri::command]
fn create_manual_snapshot(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    label: String,
) -> Result<BackupRecord, String> {
    backup::create_backup(
        &state.paths,
        &state.db,
        Path::new(&save_path),
        game_id,
        &label,
        "snapshot",
    )
}

#[tauri::command]
fn list_backups(
    state: State<AppState>,
    original_path: Option<String>,
) -> Result<Vec<BackupRecord>, String> {
    state.db.list_backups(original_path.as_deref())
}

#[tauri::command]
fn restore_backup(state: State<AppState>, backup_id: String) -> Result<BackupRecord, String> {
    backup::restore_backup(&state.paths, &state.db, &backup_id)
}

#[tauri::command]
fn delete_backup(state: State<AppState>, backup_id: String) -> Result<(), String> {
    if let Ok(Some(rec)) = state.db.get_backup(&backup_id) {
        let _ = std::fs::remove_file(&rec.backup_path);
    }
    state.db.delete_backup(&backup_id)
}

// ============================================================================
// Phase 2: Universal Memory Scanner & Cheat Tables
// ============================================================================

#[tauri::command]
fn mem_get_state(state: State<AppState>) -> Result<MemoryScannerStateSnapshot, String> {
    state.scanner.get_state_snapshot()
}

#[tauri::command]
fn mem_list_processes() -> Result<Vec<ProcessInfo>, String> {
    memory_scanner::list_processes()
}

#[tauri::command]
fn mem_attach(state: State<AppState>, pid: u32, name: String) -> Result<(), String> {
    state.scanner.attach(pid, name)
}

#[tauri::command]
fn mem_detach(state: State<AppState>) -> Result<(), String> {
    state.scanner.detach()
}

#[tauri::command]
fn mem_first_scan(
    state: State<AppState>,
    value_type: ValueType,
    mode: ScanMode,
    target: String,
    target_max: Option<String>,
) -> Result<ScanResponse, String> {
    state
        .scanner
        .first_scan(value_type, mode, target, target_max)
}

#[tauri::command]
fn mem_next_scan(
    state: State<AppState>,
    mode: ScanMode,
    target: Option<String>,
    target_max: Option<String>,
) -> Result<ScanResponse, String> {
    state.scanner.next_scan(mode, target, target_max)
}

#[tauri::command]
fn mem_set_speed_rate(state: State<AppState>, rate: f64) -> Result<f64, String> {
    state.scanner.set_speed_rate(rate)
}

#[tauri::command]
fn mem_set_hotkeys(state: State<AppState>, hotkeys: HotkeyConfig) -> Result<HotkeyConfig, String> {
    state.scanner.set_hotkeys(hotkeys)
}

#[tauri::command]
fn mem_scan_pointers(
    state: State<AppState>,
    target_address: String,
    max_offset: u64,
    max_depth: usize,
) -> Result<Vec<PointerChainResult>, String> {
    state
        .scanner
        .scan_pointers(&target_address, max_offset, max_depth)
}

#[tauri::command]
fn mem_rescan_pointers(
    state: State<AppState>,
    new_target_address: String,
) -> Result<Vec<PointerChainResult>, String> {
    state.scanner.rescan_pointers(&new_target_address)
}

#[tauri::command]
fn mem_clear_pointers(state: State<AppState>) -> Result<(), String> {
    state.scanner.clear_pointers()
}

#[tauri::command]
fn mem_add_pointer_watch(
    state: State<AppState>,
    label: String,
    module_name: String,
    base_offset: u64,
    offsets: Vec<u64>,
    value_type: ValueType,
    initial_value: String,
) -> Result<Vec<WatchEntry>, String> {
    state.scanner.add_pointer_watch(
        label,
        module_name,
        base_offset,
        offsets,
        value_type,
        initial_value,
    )
}

#[tauri::command]
fn mem_reset_scan(state: State<AppState>) -> Result<(), String> {
    state.scanner.reset_scan()
}

#[tauri::command]
fn mem_refresh_results(state: State<AppState>) -> Result<ScanResponse, String> {
    state.scanner.refresh_top_results()
}

#[tauri::command]
fn mem_write_value(
    state: State<AppState>,
    address: String,
    value_type: ValueType,
    value: String,
) -> Result<(), String> {
    state.scanner.write_value(&address, value_type, &value)
}

#[tauri::command]
fn mem_write_watch(
    state: State<AppState>,
    id: String,
    value: String,
) -> Result<Vec<WatchEntry>, String> {
    state.scanner.write_watch_entry(&id, &value)
}

#[tauri::command]
fn mem_write_all_matches(state: State<AppState>, value: String) -> Result<usize, String> {
    state.scanner.write_all_matches(&value)
}

#[tauri::command]
fn mem_undo_last_write(state: State<AppState>) -> Result<String, String> {
    state.scanner.undo_last_write()
}

// ============================================================================
// NW.js (.nw) Package Inspector, Non-Destructive Unpacker & Restore
// ============================================================================

#[tauri::command]
fn nw_inspect(install_dir: String) -> Option<NwPackageInfo> {
    nw_package::inspect_nw_in_dir(Path::new(&install_dir))
}

#[tauri::command]
fn nw_unpack(install_dir: String) -> Result<NwPackageInfo, String> {
    nw_package::unpack_nw_in_dir(Path::new(&install_dir))
}

#[tauri::command]
fn nw_restore(install_dir: String) -> Result<NwPackageInfo, String> {
    nw_package::restore_nw_backup(Path::new(&install_dir))
}

#[tauri::command]
fn mem_add_watch(
    state: State<AppState>,
    label: String,
    address: String,
    value_type: ValueType,
    initial_value: String,
) -> Result<Vec<WatchEntry>, String> {
    state
        .scanner
        .add_watch(label, address, value_type, initial_value)
}

#[tauri::command]
fn mem_update_watch(
    state: State<AppState>,
    id: String,
    label: Option<String>,
    frozen: Option<bool>,
    freeze_value: Option<String>,
) -> Result<Vec<WatchEntry>, String> {
    state
        .scanner
        .update_watch(id, label, frozen, freeze_value)
}

#[tauri::command]
fn mem_remove_watch(state: State<AppState>, id: String) -> Result<Vec<WatchEntry>, String> {
    state.scanner.remove_watch(id)
}

#[tauri::command]
fn mem_refresh_watchlist(state: State<AppState>) -> Result<Vec<WatchEntry>, String> {
    state.scanner.refresh_watchlist()
}

#[tauri::command]
fn mem_save_cheat_table(state: State<AppState>, table_name: String) -> Result<String, String> {
    state.scanner.save_cheat_table(&state.paths, &table_name)
}

#[tauri::command]
fn mem_list_cheat_tables(state: State<AppState>) -> Result<Vec<CheatTableFile>, String> {
    MemoryScanner::list_cheat_tables(&state.paths)
}

#[tauri::command]
fn mem_load_cheat_table(
    state: State<AppState>,
    table_name: String,
) -> Result<Vec<WatchEntry>, String> {
    state.scanner.load_cheat_table(&state.paths, &table_name)
}

#[tauri::command]
fn mem_delete_cheat_table(state: State<AppState>, table_name: String) -> Result<(), String> {
    MemoryScanner::delete_cheat_table(&state.paths, &table_name)
}

// ============================================================================
// Phase 2: RPG Maker MV/MZ Local Live Cheat Bridge
// ============================================================================

#[tauri::command]
fn rpgm_bridge_status(state: State<AppState>) -> RpgmBridgeStatus {
    state.rpgm_bridge.get_status()
}

#[tauri::command]
fn rpgm_bridge_set_cheats(
    state: State<AppState>,
    cheats: RpgmBridgeCheats,
) -> RpgmBridgeCheats {
    state.rpgm_bridge.set_cheats(cheats)
}

#[tauri::command]
fn rpgm_bridge_push_action(state: State<AppState>, action: RpgmBridgeAction) {
    state.rpgm_bridge.push_action(action);
}

#[tauri::command]
fn rpgm_bridge_check_install(install_dir: String) -> BridgeInstallStatus {
    rpgm_bridge::check_bridge_install_status(Path::new(&install_dir))
}

#[tauri::command]
fn rpgm_bridge_install(
    state: State<AppState>,
    install_dir: String,
) -> Result<BridgeInstallStatus, String> {
    rpgm_bridge::install_bridge_plugin(Path::new(&install_dir), state.rpgm_bridge.port())
}

#[tauri::command]
fn rpgm_bridge_uninstall(install_dir: String) -> Result<BridgeInstallStatus, String> {
    rpgm_bridge::uninstall_bridge_plugin(Path::new(&install_dir))
}

// ============================================================================
// Phase 2: Unity BepInEx + UnityExplorer Auto-Installer
// ============================================================================

#[tauri::command]
fn unity_bepinex_inspect(install_dir: String) -> Result<BepInExStatus, String> {
    unity_bepinex::inspect_bepinex(Path::new(&install_dir))
}

#[tauri::command]
fn unity_bepinex_install(install_dir: String) -> Result<BepInExStatus, String> {
    unity_bepinex::install_bepinex(Path::new(&install_dir))
}

#[tauri::command]
fn unity_bepinex_uninstall(install_dir: String) -> Result<BepInExStatus, String> {
    unity_bepinex::uninstall_bepinex(Path::new(&install_dir))
}

#[tauri::command]
fn unity_explorer_install(install_dir: String) -> Result<BepInExStatus, String> {
    unity_bepinex::install_unity_explorer(Path::new(&install_dir))
}

#[tauri::command]
fn unity_bepinex_toggle_plugin(
    install_dir: String,
    file_name: String,
    enable: bool,
) -> Result<BepInExStatus, String> {
    unity_bepinex::toggle_plugin(Path::new(&install_dir), &file_name, enable)
}

// ============================================================================
// Phase 2.5: Engine Save Editor Expansion (RGSS, Unreal GVAS, Godot, Wolf RPG)
// ============================================================================

#[tauri::command]
fn load_rgss_save(save_path: String) -> Result<RgssSaveView, String> {
    save_rgss::load_rgss_save(Path::new(&save_path))
}

#[tauri::command]
fn apply_rgss_patch(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    patch: RgssSavePatch,
) -> Result<BackupRecord, String> {
    save_rgss::apply_rgss_patch(&state.paths, &state.db, Path::new(&save_path), game_id, &patch)
}

#[tauri::command]
fn load_gvas_save(save_path: String) -> Result<GvasSaveView, String> {
    save_gvas::load_gvas_save(Path::new(&save_path))
}

#[tauri::command]
fn apply_gvas_patches(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    patches: Vec<GvasPatchEntry>,
) -> Result<BackupRecord, String> {
    save_gvas::apply_gvas_patches(&state.paths, &state.db, Path::new(&save_path), game_id, &patches)
}

#[tauri::command]
fn discover_godot_userdata(game_name_hint: Option<String>) -> Vec<GodotProjectSaves> {
    save_godot::discover_godot_userdata(game_name_hint.as_deref())
}

#[tauri::command]
fn load_godot_config(save_path: String) -> Result<GodotConfigView, String> {
    save_godot::load_godot_config(Path::new(&save_path))
}

#[tauri::command]
fn save_godot_config(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    entries: Vec<GodotConfigEntry>,
) -> Result<BackupRecord, String> {
    save_godot::save_godot_config(&state.paths, &state.db, Path::new(&save_path), game_id, &entries)
}

#[tauri::command]
fn inspect_wolf_save(save_path: String) -> Result<WolfSaveView, String> {
    save_wolf::inspect_wolf_save(Path::new(&save_path))
}

#[tauri::command]
fn scan_wolf_int32(save_path: String, target: i32) -> Result<Vec<WolfIntMatch>, String> {
    save_wolf::scan_wolf_int32(Path::new(&save_path), target)
}

#[tauri::command]
fn patch_wolf_int32(
    state: State<AppState>,
    save_path: String,
    game_id: Option<String>,
    patches: Vec<WolfPatchEntry>,
) -> Result<BackupRecord, String> {
    save_wolf::patch_wolf_int32(&state.paths, &state.db, Path::new(&save_path), game_id, &patches)
}

// ============================================================================
// v0.11.0: Unity Live Bridge (BepInEx Mono + IL2CPP) & RGSS / Wolf Auto-Live
// ============================================================================

#[tauri::command]
fn unity_bridge_status(state: State<AppState>) -> Result<UnityBridgeStatus, String> {
    let _ = state.unity_bridge.ensure_started()?;
    Ok(state.unity_bridge.status())
}

#[tauri::command]
fn unity_bridge_command(
    state: State<AppState>,
    action: String,
    target_id: Option<String>,
    value: Option<String>,
    query: Option<String>,
    float_val: Option<f32>,
) -> Result<u64, String> {
    state
        .unity_bridge
        .queue_command(action, target_id, value, query, float_val)
}

#[tauri::command]
fn unity_bridge_check_install(install_dir: String) -> Result<UnityBridgeInstallStatus, String> {
    unity_bridge::check_unity_bridge_install(Path::new(&install_dir))
}

#[tauri::command]
fn unity_bridge_install(install_dir: String) -> Result<UnityBridgeInstallStatus, String> {
    unity_bridge::install_unity_bridge(Path::new(&install_dir))
}

#[tauri::command]
fn unity_bridge_uninstall(install_dir: String) -> Result<UnityBridgeInstallStatus, String> {
    unity_bridge::uninstall_unity_bridge(Path::new(&install_dir))
}

#[tauri::command]
fn wolf_inspect_basicdata(install_dir: String) -> Result<WolfBasicDataReport, String> {
    engine_live_finder::wolf_inspect_basicdata(Path::new(&install_dir))
}

#[tauri::command]
fn rgss_inspect_process(pid: u32) -> Result<RgssProcessInfo, String> {
    engine_live_finder::rgss_inspect_process(pid)
}

#[tauri::command]
fn rgss_auto_locate_live(
    pid: u32,
    gold: Option<i64>,
    secondary_val: Option<i64>,
    save_path: Option<String>,
    max_distance: Option<usize>,
) -> Result<AutoLocateResponse, String> {
    engine_live_finder::rgss_auto_locate_live(pid, gold, secondary_val, save_path, max_distance)
}

#[tauri::command]
fn wolf_auto_locate_live(
    pid: u32,
    primary_val: i64,
    secondary_val: Option<i64>,
    max_distance: Option<usize>,
) -> Result<AutoLocateResponse, String> {
    engine_live_finder::wolf_auto_locate_live(pid, primary_val, secondary_val, max_distance)
}

#[tauri::command]
fn classic_live_write(
    pid: u32,
    address_hex: String,
    new_value: i64,
    encoding: String,
) -> Result<(), String> {
    engine_live_finder::classic_live_write(pid, &address_hex, new_value, &encoding)
}

pub fn run() {
    let portable_paths = PortablePaths::init().expect("Failed to initialize portable data paths");
    let db = Database::open(&portable_paths.db_file).expect("Failed to open portable SQLite DB");
    let scanner = MemoryScanner::new();
    let rpgm_bridge = RpgmBridgeServer::start();
    let unity_bridge = UnityBridgeServer::new();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            paths: portable_paths,
            db,
            scanner,
            rpgm_bridge,
            unity_bridge,
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            handle_dropped_path,
            list_games,
            detect_game_folder,
            add_game_from_folder,
            scan_and_import_folder,
            update_game_meta,
            detect_locale_emulator,
            set_locale_emulator_path,
            launch_game_smart,
            delete_game,
            launch_game,
            open_in_explorer,
            list_save_files_in_dir,
            load_rpgm_save,
            preview_rpgm_patch,
            apply_rpgm_patch,
            read_unity_prefs,
            write_unity_prefs,
            inspect_universal_save,
            apply_universal_save,
            create_manual_snapshot,
            list_backups,
            restore_backup,
            delete_backup,
            mem_get_state,
            mem_list_processes,
            mem_attach,
            mem_detach,
            mem_first_scan,
            mem_next_scan,
            mem_set_speed_rate,
            mem_set_hotkeys,
            mem_scan_pointers,
            mem_rescan_pointers,
            mem_clear_pointers,
            mem_add_pointer_watch,
            mem_reset_scan,
            mem_refresh_results,
            mem_write_value,
            mem_write_watch,
            mem_write_all_matches,
            mem_undo_last_write,
            nw_inspect,
            nw_unpack,
            nw_restore,
            mem_add_watch,
            mem_update_watch,
            mem_remove_watch,
            mem_refresh_watchlist,
            mem_save_cheat_table,
            mem_list_cheat_tables,
            mem_load_cheat_table,
            mem_delete_cheat_table,
            rpgm_bridge_status,
            rpgm_bridge_set_cheats,
            rpgm_bridge_push_action,
            rpgm_bridge_check_install,
            rpgm_bridge_install,
            rpgm_bridge_uninstall,
            unity_bepinex_inspect,
            unity_bepinex_install,
            unity_bepinex_uninstall,
            unity_explorer_install,
            unity_bepinex_toggle_plugin,
            load_rgss_save,
            apply_rgss_patch,
            load_gvas_save,
            apply_gvas_patches,
            discover_godot_userdata,
            load_godot_config,
            save_godot_config,
            inspect_wolf_save,
            scan_wolf_int32,
            patch_wolf_int32,
            unity_bridge_status,
            unity_bridge_command,
            unity_bridge_check_install,
            unity_bridge_install,
            unity_bridge_uninstall,
            wolf_inspect_basicdata,
            rgss_inspect_process,
            rgss_auto_locate_live,
            wolf_auto_locate_live,
            classic_live_write,
        ])
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                use tauri::Manager;
                if let Some(state) = window.try_state::<AppState>() {
                    state.scanner.ensure_resumed();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running RINIGTool");
}
