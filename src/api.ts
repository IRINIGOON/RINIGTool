import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppInfo,
  AutoLocateResponse,
  BackupRecord,
  BepInExStatus,
  BridgeInstallStatus,
  CheatTableFile,
  DetectedEngine,
  DiffEntry,
  DropHandleResult,
  GameRecord,
  GodotConfigEntry,
  GodotConfigView,
  GodotProjectSaves,
  GvasPatchEntry,
  GvasSaveView,
  HotkeyConfig,
  LocaleEmulatorStatus,
  MemoryScannerState,
  NwPackageInfo,
  PointerChainResult,
  ProcessInfo,
  RgssProcessInfo,
  RgssSavePatch,
  RgssSaveView,
  RpgmBridgeCheats,
  RpgmBridgeStatus,
  RpgmSavePatch,
  RpgmSaveView,
  SaveApplyResult,
  SaveFileCandidate,
  ScanMode,
  ScanResponse,
  SmartLaunchResult,
  UnityBridgeInstallStatus,
  UnityBridgeStatus,
  UnityPrefsBundle,
  UniversalSaveView,
  ValueType,
  WatchEntry,
  WolfBasicDataReport,
  WolfIntMatch,
  WolfSaveView,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  handleDroppedPath: (droppedPath: string) =>
    invoke<DropHandleResult>("handle_dropped_path", { droppedPath }),
  openInExplorer: (targetPath: string) =>
    invoke<void>("open_in_explorer", { targetPath }),

  // Game Library
  listGames: () => invoke<GameRecord[]>("list_games"),
  detectGameFolder: (folderPath: string) =>
    invoke<DetectedEngine>("detect_game_folder", { folderPath }),
  addGameFromFolder: (folderPath: string) =>
    invoke<[GameRecord, DetectedEngine]>("add_game_from_folder", { folderPath }),
  scanAndImportFolder: (rootFolder: string) =>
    invoke<GameRecord[]>("scan_and_import_folder", { rootFolder }),
  updateGameMeta: (payload: {
    id: string;
    name?: string | null;
    tags?: string[] | null;
    favorite?: boolean | null;
    notes?: string | null;
    saveDir?: string | null;
    launchArgs?: string | null;
    useLocaleEmulator?: boolean | null;
    localeProfile?: string | null;
  }) => invoke<void>("update_game_meta", payload),
  detectLocaleEmulator: () =>
    invoke<LocaleEmulatorStatus>("detect_locale_emulator"),
  setLocaleEmulatorPath: (path: string) =>
    invoke<LocaleEmulatorStatus>("set_locale_emulator_path", { path }),
  launchGameSmart: (gameId: string, withLiveCheat: boolean) =>
    invoke<SmartLaunchResult>("launch_game_smart", { gameId, withLiveCheat }),
  deleteGame: (id: string) => invoke<void>("delete_game", { id }),
  launchGame: (exePath: string) => invoke<void>("launch_game", { exePath }),
  listSaveFilesInDir: (dirPath: string) =>
    invoke<SaveFileCandidate[]>("list_save_files_in_dir", { dirPath }),

  // RPG Maker MV / MZ Save Editor
  loadRpgmSave: (savePath: string, installDir?: string | null) =>
    invoke<RpgmSaveView>("load_rpgm_save", {
      savePath,
      installDir: installDir ?? null,
    }),
  previewRpgmPatch: (savePath: string, patch: RpgmSavePatch) =>
    invoke<DiffEntry[]>("preview_rpgm_patch", { savePath, patch }),
  applyRpgmPatch: (
    savePath: string,
    gameId: string | null,
    patch: RpgmSavePatch
  ) => invoke<SaveApplyResult>("apply_rpgm_patch", { savePath, gameId, patch }),

  // Unity Save & PlayerPrefs
  readUnityPrefs: (company: string, product: string) =>
    invoke<UnityPrefsBundle>("read_unity_prefs", { company, product }),
  writeUnityPrefs: (
    company: string,
    product: string,
    updates: { rawKey: string; valueType: string; value: string }[]
  ) => invoke<string>("write_unity_prefs", { company, product, updates }),

  // Universal Save Inspector
  inspectUniversalSave: (savePath: string) =>
    invoke<UniversalSaveView>("inspect_universal_save", { savePath }),
  applyUniversalSave: (payload: {
    savePath: string;
    gameId: string | null;
    codec: string;
    jsonContent: unknown | null;
    textContent: string | null;
  }) => invoke<BackupRecord>("apply_universal_save", payload),

  // Backups & Snapshots
  createManualSnapshot: (
    savePath: string,
    gameId: string | null,
    label: string
  ) => invoke<BackupRecord>("create_manual_snapshot", { savePath, gameId, label }),
  listBackups: (originalPath?: string | null) =>
    invoke<BackupRecord[]>("list_backups", { originalPath: originalPath ?? null }),
  restoreBackup: (backupId: string) =>
    invoke<BackupRecord>("restore_backup", { backupId }),
  deleteBackup: (backupId: string) =>
    invoke<void>("delete_backup", { backupId }),

  // Phase 2: Universal Memory Scanner
  memGetState: () => invoke<MemoryScannerState>("mem_get_state"),
  memListProcesses: () => invoke<ProcessInfo[]>("mem_list_processes"),
  memAttach: (pid: number, name: string) =>
    invoke<void>("mem_attach", { pid, name }),
  memDetach: () => invoke<void>("mem_detach"),
  memFirstScan: (
    valueType: ValueType,
    mode: ScanMode,
    target: string,
    targetMax?: string | null
  ) =>
    invoke<ScanResponse>("mem_first_scan", {
      valueType,
      mode,
      target,
      targetMax: targetMax ?? null,
    }),
  memNextScan: (
    mode: ScanMode,
    target?: string | null,
    targetMax?: string | null
  ) =>
    invoke<ScanResponse>("mem_next_scan", {
      mode,
      target: target ?? null,
      targetMax: targetMax ?? null,
    }),
  memSetSpeedRate: (rate: number) =>
    invoke<number>("mem_set_speed_rate", { rate }),
  memSetHotkeys: (hotkeys: HotkeyConfig) =>
    invoke<HotkeyConfig>("mem_set_hotkeys", { hotkeys }),
  memScanPointers: (
    targetAddress: string,
    maxOffset: number,
    maxDepth: number
  ) =>
    invoke<PointerChainResult[]>("mem_scan_pointers", {
      targetAddress,
      maxOffset,
      maxDepth,
    }),
  memRescanPointers: (newTargetAddress: string) =>
    invoke<PointerChainResult[]>("mem_rescan_pointers", { newTargetAddress }),
  memClearPointers: () => invoke<void>("mem_clear_pointers"),
  memAddPointerWatch: (payload: {
    label: string;
    moduleName: string;
    baseOffset: number;
    offsets: number[];
    valueType: ValueType;
    initialValue: string;
  }) => invoke<WatchEntry[]>("mem_add_pointer_watch", payload),
  memResetScan: () => invoke<void>("mem_reset_scan"),
  memRefreshResults: () => invoke<ScanResponse>("mem_refresh_results"),
  memWriteValue: (address: string, valueType: ValueType, value: string) =>
    invoke<void>("mem_write_value", { address, valueType, value }),
  memWriteWatch: (id: string, value: string) =>
    invoke<WatchEntry[]>("mem_write_watch", { id, value }),
  memWriteAllMatches: (value: string) =>
    invoke<number>("mem_write_all_matches", { value }),
  memUndoLastWrite: () => invoke<string>("mem_undo_last_write"),

  // NW.js (.nw) Package Support
  nwInspect: (installDir: string) =>
    invoke<NwPackageInfo | null>("nw_inspect", { installDir }),
  nwUnpack: (installDir: string) =>
    invoke<NwPackageInfo>("nw_unpack", { installDir }),
  nwRestore: (installDir: string) =>
    invoke<NwPackageInfo>("nw_restore", { installDir }),
  memAddWatch: (
    label: string,
    address: string,
    valueType: ValueType,
    initialValue: string
  ) =>
    invoke<WatchEntry[]>("mem_add_watch", {
      label,
      address,
      valueType,
      initialValue,
    }),
  memUpdateWatch: (payload: {
    id: string;
    label?: string | null;
    frozen?: boolean | null;
    freezeValue?: string | null;
  }) => invoke<WatchEntry[]>("mem_update_watch", payload),
  memRemoveWatch: (id: string) => invoke<WatchEntry[]>("mem_remove_watch", { id }),
  memRefreshWatchlist: () => invoke<WatchEntry[]>("mem_refresh_watchlist"),
  memSaveCheatTable: (tableName: string) =>
    invoke<string>("mem_save_cheat_table", { tableName }),
  memListCheatTables: () => invoke<CheatTableFile[]>("mem_list_cheat_tables"),
  memLoadCheatTable: (tableName: string) =>
    invoke<WatchEntry[]>("mem_load_cheat_table", { tableName }),
  memDeleteCheatTable: (tableName: string) =>
    invoke<void>("mem_delete_cheat_table", { tableName }),

  // Phase 2: RPG Maker MV/MZ Local Live Bridge
  rpgmBridgeStatus: () => invoke<RpgmBridgeStatus>("rpgm_bridge_status"),
  rpgmBridgeSetCheats: (cheats: RpgmBridgeCheats) =>
    invoke<RpgmBridgeCheats>("rpgm_bridge_set_cheats", { cheats }),
  rpgmBridgePushAction: (action: {
    kind: string;
    value?: unknown;
    id?: number;
    extra?: string;
  }) => invoke<void>("rpgm_bridge_push_action", { action }),
  rpgmBridgeCheckInstall: (installDir: string) =>
    invoke<BridgeInstallStatus>("rpgm_bridge_check_install", { installDir }),
  rpgmBridgeInstall: (installDir: string) =>
    invoke<BridgeInstallStatus>("rpgm_bridge_install", { installDir }),
  rpgmBridgeUninstall: (installDir: string) =>
    invoke<BridgeInstallStatus>("rpgm_bridge_uninstall", { installDir }),

  // Phase 2: Unity BepInEx & UnityExplorer Auto-Installer
  unityBepinexInspect: (installDir: string) =>
    invoke<BepInExStatus>("unity_bepinex_inspect", { installDir }),
  unityBepinexInstall: (installDir: string) =>
    invoke<BepInExStatus>("unity_bepinex_install", { installDir }),
  unityBepinexUninstall: (installDir: string) =>
    invoke<BepInExStatus>("unity_bepinex_uninstall", { installDir }),
  unityExplorerInstall: (installDir: string) =>
    invoke<BepInExStatus>("unity_explorer_install", { installDir }),
  unityBepinexTogglePlugin: (
    installDir: string,
    fileName: string,
    enable: boolean
  ) =>
    invoke<BepInExStatus>("unity_bepinex_toggle_plugin", {
      installDir,
      fileName,
      enable,
    }),

  // Phase 2.5: Engine Save Editors (RGSS, Unreal GVAS, Godot, Wolf RPG)
  loadRgssSave: (savePath: string) =>
    invoke<RgssSaveView>("load_rgss_save", { savePath }),
  applyRgssPatch: (
    savePath: string,
    gameId: string | null,
    patch: RgssSavePatch
  ) => invoke<BackupRecord>("apply_rgss_patch", { savePath, gameId, patch }),

  loadGvasSave: (savePath: string) =>
    invoke<GvasSaveView>("load_gvas_save", { savePath }),
  applyGvasPatches: (
    savePath: string,
    gameId: string | null,
    patches: GvasPatchEntry[]
  ) => invoke<BackupRecord>("apply_gvas_patches", { savePath, gameId, patches }),

  discoverGodotUserdata: (gameNameHint?: string | null) =>
    invoke<GodotProjectSaves[]>("discover_godot_userdata", {
      gameNameHint: gameNameHint ?? null,
    }),
  loadGodotConfig: (savePath: string) =>
    invoke<GodotConfigView>("load_godot_config", { savePath }),
  saveGodotConfig: (
    savePath: string,
    gameId: string | null,
    entries: GodotConfigEntry[]
  ) => invoke<BackupRecord>("save_godot_config", { savePath, gameId, entries }),

  inspectWolfSave: (savePath: string) =>
    invoke<WolfSaveView>("inspect_wolf_save", { savePath }),
  scanWolfInt32: (savePath: string, target: number) =>
    invoke<WolfIntMatch[]>("scan_wolf_int32", { savePath, target }),
  patchWolfInt32: (
    savePath: string,
    gameId: string | null,
    patches: { offset: number; newValue: number }[]
  ) => invoke<BackupRecord>("patch_wolf_int32", { savePath, gameId, patches }),

  // v0.11.0: Unity Live Bridge (BepInEx Mono + IL2CPP)
  unityBridgeStatus: () => invoke<UnityBridgeStatus>("unity_bridge_status"),
  unityBridgeCommand: (payload: {
    action: string;
    targetId?: string | null;
    value?: string | null;
    query?: string | null;
    floatVal?: number | null;
  }) => invoke<number>("unity_bridge_command", payload),
  unityBridgeCheckInstall: (installDir: string) =>
    invoke<UnityBridgeInstallStatus>("unity_bridge_check_install", { installDir }),
  unityBridgeInstall: (installDir: string) =>
    invoke<UnityBridgeInstallStatus>("unity_bridge_install", { installDir }),
  unityBridgeUninstall: (installDir: string) =>
    invoke<UnityBridgeInstallStatus>("unity_bridge_uninstall", { installDir }),

  // v0.11.0: RGSS (XP/VX/Ace) & Wolf RPG Auto-Live Inspector
  wolfInspectBasicdata: (installDir: string) =>
    invoke<WolfBasicDataReport>("wolf_inspect_basicdata", { installDir }),
  rgssInspectProcess: (pid: number) =>
    invoke<RgssProcessInfo>("rgss_inspect_process", { pid }),
  rgssAutoLocateLive: (payload: {
    pid: number;
    gold?: number | null;
    secondaryVal?: number | null;
    savePath?: string | null;
    maxDistance?: number | null;
  }) => invoke<AutoLocateResponse>("rgss_auto_locate_live", payload),
  wolfAutoLocateLive: (payload: {
    pid: number;
    primaryVal: number;
    secondaryVal?: number | null;
    maxDistance?: number | null;
  }) => invoke<AutoLocateResponse>("wolf_auto_locate_live", payload),
  classicLiveWrite: (
    pid: number,
    addressHex: string,
    newValue: number,
    encoding: "rgss" | "i32"
  ) =>
    invoke<void>("classic_live_write", {
      pid,
      addressHex,
      newValue,
      encoding,
    }),

  // Native Dialogs
  pickFolder: async (title: string): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === "string" ? selected : null;
  },
  pickExeFile: async (title: string): Promise<string | null> => {
    const selected = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: "Executable", extensions: ["exe"] }],
    });
    return typeof selected === "string" ? selected : null;
  },
  pickSaveFile: async (title: string): Promise<string | null> => {
    const selected = await open({
      directory: false,
      multiple: false,
      title,
      filters: [
        {
          name: "Game Save Files",
          extensions: [
            "rpgsave",
            "rmmzsave",
            "rvdata2",
            "rvdata",
            "rxdata",
            "sav",
            "save",
            "cfg",
            "json",
            "es3",
            "xml",
            "ini",
            "dat",
            "txt",
          ],
        },
        { name: "All Files", extensions: ["*"] },
      ],
    });
    return typeof selected === "string" ? selected : null;
  },
};
