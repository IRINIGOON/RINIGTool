import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Cpu,
  FileSearch,
  FolderOpen,
  FolderPlus,
  Gamepad2,
  HardDrive,
  History,
  PackageOpen,
  RefreshCw,
  RotateCcw,
  Upload,
  Wrench,
  Zap,
} from "lucide-react";
import { api } from "./api";
import { BackupsPanel } from "./components/BackupsPanel";
import {
  GodotEditor,
  GvasEditor,
  RgssEditor,
  WolfRpgEditor,
} from "./components/ExtraEngineEditors";
import { GameManagerView } from "./components/GameManagerView";
import { LiveCheatsPanel } from "./components/LiveCheatsPanel";
import { RpgmEditor } from "./components/RpgmEditor";
import { UnityEditor } from "./components/UnityEditor";
import { UniversalEditor } from "./components/UniversalEditor";
import type {
  AppInfo,
  DetectedEngine,
  GameRecord,
  LocaleEmulatorStatus,
  SaveFileCandidate,
} from "./types";

type NavPage = "editor" | "library" | "backups" | "cheats";

function engineBadgeColor(engine: string): string {
  const e = engine.toLowerCase();
  if (e.includes("rpg maker mz") || e.includes("rpg maker mv")) {
    return "bg-cyan-500/15 text-cyan-300 border-cyan-500/30";
  }
  if (e.includes("nw.js") || e.includes("electron") || e.includes("tyrano")) {
    return "bg-teal-500/15 text-teal-300 border-teal-500/30";
  }
  if (e.includes("unity")) {
    return "bg-violet-500/15 text-violet-300 border-violet-500/30";
  }
  if (e.includes("unreal")) {
    return "bg-blue-500/15 text-blue-300 border-blue-500/30";
  }
  if (e.includes("godot")) {
    return "bg-sky-500/15 text-sky-300 border-sky-500/30";
  }
  if (e.includes("monogame") || e.includes("löve2d") || e.includes("gamemaker")) {
    return "bg-emerald-500/15 text-emerald-300 border-emerald-500/30";
  }
  if (
    e.includes("rpg maker") ||
    e.includes("wolf") ||
    e.includes("srpg") ||
    e.includes("bakin")
  ) {
    return "bg-amber-500/15 text-amber-300 border-amber-500/30";
  }
  if (e.includes("java") || e.includes("flash") || e.includes("clickteam")) {
    return "bg-rose-500/15 text-rose-300 border-rose-500/30";
  }
  return "bg-slate-700/40 text-slate-300 border-slate-600/40";
}

export default function App() {
  const [page, setPage] = useState<NavPage>("editor");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [games, setGames] = useState<GameRecord[]>([]);
  const [toast, setToast] = useState<{ msg: string; tone: "ok" | "err" } | null>(
    null
  );
  const [backupRefresh, setBackupRefresh] = useState(0);
  const [draggingOver, setDraggingOver] = useState(false);

  // Library & Phase 3/4 Launcher State
  const [scanning, setScanning] = useState(false);
  const [nwBusy, setNwBusy] = useState(false);
  const [saveReloadNonce, setSaveReloadNonce] = useState(0);
  const [leStatus, setLeStatus] = useState<LocaleEmulatorStatus | null>(null);
  const [preferredCheatTab, setPreferredCheatTab] = useState<
    "memory" | "rpgm" | "unity" | "classic"
  >("memory");
  const [autoAttachTarget, setAutoAttachTarget] = useState<{
    pid: number;
    name: string;
  } | null>(null);
  const [autoFilterProcessName, setAutoFilterProcessName] = useState<
    string | null
  >(null);
  const [autoLaunchOnDrop, setAutoLaunchOnDrop] = useState<boolean>(() => {
    try {
      const saved = window.localStorage.getItem("rinig_auto_launch_drop");
      return saved === null ? true : saved === "true";
    } catch {
      return true;
    }
  });
  const autoLaunchOnDropRef = useRef<boolean>(autoLaunchOnDrop);
  useEffect(() => {
    autoLaunchOnDropRef.current = autoLaunchOnDrop;
    try {
      window.localStorage.setItem(
        "rinig_auto_launch_drop",
        String(autoLaunchOnDrop)
      );
    } catch {
      // ignore
    }
  }, [autoLaunchOnDrop]);
  const [editingLaunchGame, setEditingLaunchGame] = useState<GameRecord | null>(
    null
  );
  const [editArgs, setEditArgs] = useState("");
  const [editUseLe, setEditUseLe] = useState(false);
  const [editLeProfile, setEditLeProfile] = useState("");
  const [editNotes, setEditNotes] = useState("");

  // Active Save Editor Context
  const [selectedGame, setSelectedGame] = useState<GameRecord | null>(null);
  const selectedGameRef = useRef<GameRecord | null>(null);
  useEffect(() => {
    selectedGameRef.current = selectedGame;
  }, [selectedGame]);
  const [detectedCtx, setDetectedCtx] = useState<DetectedEngine | null>(null);
  const [saveCandidates, setSaveCandidates] = useState<SaveFileCandidate[]>([]);
  const [activeSavePath, setActiveSavePath] = useState<string | null>(null);
  const [editorMode, setEditorMode] = useState<
    "rpgm" | "rgss" | "unity" | "gvas" | "godot" | "wolf" | "universal"
  >("universal");

  const inferEditorModeForFile = (
    filePath: string,
    engineHint?: string
  ): "rpgm" | "rgss" | "unity" | "gvas" | "godot" | "wolf" | "universal" => {
    const lower = filePath.toLowerCase();
    if (lower.endsWith(".rpgsave") || lower.endsWith(".rmmzsave")) return "rpgm";
    if (
      lower.endsWith(".rvdata2") ||
      lower.endsWith(".rvdata") ||
      lower.endsWith(".rxdata")
    )
      return "rgss";
    if (lower.endsWith(".cfg")) return "godot";
    if (lower.endsWith(".sav")) {
      if (engineHint?.toLowerCase().includes("wolf")) return "wolf";
      if (engineHint?.toLowerCase().includes("unreal")) return "gvas";
      return "gvas";
    }
    return "universal";
  };

  const notify = (msg: string, tone: "ok" | "err" = "ok") => {
    setToast({ msg, tone });
    window.setTimeout(() => {
      setToast((prev) => (prev?.msg === msg ? null : prev));
    }, 4500);
  };

  const refreshGames = async () => {
    try {
      const list = await api.listGames();
      setGames(list);
    } catch (e) {
      notify(`Gagal memuat library: ${e}`, "err");
    }
  };

  const openGameWithDetected = (game: GameRecord, detected: DetectedEngine) => {
    setSelectedGame(game);
    setDetectedCtx(detected);
    setSaveCandidates(detected.saveFiles);
    setActiveSavePath(null);
    setPage("editor");

    if (detected.unityInfo) {
      setEditorMode("unity");
    } else if (
      detected.engine === "RPG Maker MV" ||
      detected.engine === "RPG Maker MZ"
    ) {
      setEditorMode("rpgm");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    } else if (
      detected.engine === "RPG Maker VX Ace" ||
      detected.engine === "RPG Maker VX" ||
      detected.engine === "RPG Maker XP"
    ) {
      setEditorMode("rgss");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    } else if (detected.engine === "Unreal Engine") {
      setEditorMode("gvas");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    } else if (detected.engine === "Godot Engine") {
      setEditorMode("godot");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    } else if (detected.engine === "Wolf RPG Editor") {
      setEditorMode("wolf");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    } else {
      setEditorMode("universal");
      if (detected.saveFiles.length > 0) {
        setActiveSavePath(detected.saveFiles[0].path);
      }
    }
  };

  const openGameInEditor = async (game: GameRecord) => {
    try {
      const detected = await api.detectGameFolder(game.installDir);
      openGameWithDetected(game, detected);
    } catch (e) {
      notify(`Gagal membaca folder game: ${e}`, "err");
    }
  };

  useEffect(() => {
    api.getAppInfo().then(setAppInfo).catch(() => {});
    api.detectLocaleEmulator().then(setLeStatus).catch(() => {});
    refreshGames();

    // Global Native Drag & Drop Listener (supports Game.exe, Game Folder, or Save File!)
    let unlisten: (() => void) | null = null;
    getCurrentWebview()
      .onDragDropEvent(async (event) => {
        if (event.payload.type === "over" || event.payload.type === "enter") {
          setDraggingOver(true);
        } else if (event.payload.type === "leave") {
          setDraggingOver(false);
        } else if (event.payload.type === "drop") {
          setDraggingOver(false);
          const firstPath = event.payload.paths?.[0];
          if (!firstPath) return;
          try {
            const res = await api.handleDroppedPath(firstPath);
            if (res.kind === "game" && res.game && res.detected) {
              await refreshGames();
              setSelectedGame(res.game);
              setDetectedCtx(res.detected);
              setSaveCandidates(res.detected.saveFiles);

              if (autoLaunchOnDropRef.current && res.game.exePath) {
                try {
                  const launchRes = await api.launchGameSmart(res.game.id, true);
                  notify(
                    `Auto-Detect (${res.detected.engine}) → ${launchRes.message}`,
                    "ok"
                  );
                  if (launchRes.recommendedCheatTab) {
                    setPreferredCheatTab(launchRes.recommendedCheatTab);
                  }
                  if (launchRes.recommendedCheatTab === "memory") {
                    if (launchRes.spawnedPid && launchRes.processName) {
                      setAutoAttachTarget({
                        pid: launchRes.spawnedPid,
                        name: launchRes.processName,
                      });
                    } else if (launchRes.processName) {
                      setAutoFilterProcessName(launchRes.processName);
                    }
                  }
                  setPage("cheats");
                  return;
                } catch (launchErr) {
                  notify(
                    `Terdeteksi ${res.game.name}, tetapi gagal auto-launch: ${launchErr}`,
                    "err"
                  );
                }
              } else {
                notify(
                  `Terdeteksi via Drag & Drop: ${res.game.name} (${res.detected.engine})`,
                  "ok"
                );
              }
              openGameWithDetected(res.game, res.detected);
            } else if (res.kind === "save_file" && res.savePath) {
              setActiveSavePath(res.savePath);
              setEditorMode(
                inferEditorModeForFile(
                  res.savePath,
                  selectedGameRef.current?.engine
                )
              );
              setPage("editor");
              notify(`Membuka file save via Drag & Drop.`, "ok");
            }
          } catch (e) {
            notify(`Gagal memproses file drop: ${e}`, "err");
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      if (unlisten) unlisten();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleOpenStandaloneSave = async () => {
    const picked = await api.pickSaveFile("Pilih File Save Game");
    if (!picked) return;
    setActiveSavePath(picked);
    setEditorMode(inferEditorModeForFile(picked, selectedGame?.engine));
    setPage("editor");
  };

  const handleAddSingleGame = async () => {
    const folder = await api.pickFolder("Pilih Folder Game");
    if (!folder) return;
    try {
      const [saved, detected] = await api.addGameFromFolder(folder);
      notify(`Ditambahkan: ${saved.name} (${detected.engine})`, "ok");
      await refreshGames();
      openGameWithDetected(saved, detected);
    } catch (e) {
      notify(`Gagal menambahkan game: ${e}`, "err");
    }
  };

  const handleScanRootFolder = async () => {
    const folder = await api.pickFolder("Pilih Folder Induk Game untuk Auto-Scan");
    if (!folder) return;
    setScanning(true);
    try {
      const imported = await api.scanAndImportFolder(folder);
      notify(`Auto-scan selesai: ${imported.length} game ditemukan & diimpor.`, "ok");
      await refreshGames();
      setPage("library");
    } catch (e) {
      notify(`Auto-scan gagal: ${e}`, "err");
    } finally {
      setScanning(false);
    }
  };

  const handleToggleFavorite = async (g: GameRecord) => {
    try {
      await api.updateGameMeta({ id: g.id, favorite: !g.favorite });
      await refreshGames();
    } catch (e) {
      notify(`Gagal update favorit: ${e}`, "err");
    }
  };

  const handleAddTag = async (g: GameRecord) => {
    const raw = window.prompt("Masukkan tag baru (misal: RPG, Action, Completed):");
    if (!raw || !raw.trim()) return;
    const tag = raw.trim();
    const nextTags = Array.from(new Set([...g.tags, tag]));
    try {
      await api.updateGameMeta({ id: g.id, tags: nextTags });
      await refreshGames();
    } catch (e) {
      notify(`Gagal menambah tag: ${e}`, "err");
    }
  };

  const handleDeleteGame = async (g: GameRecord) => {
    try {
      await api.deleteGame(g.id);
      if (selectedGame?.id === g.id) {
        setSelectedGame(null);
        setDetectedCtx(null);
      }
      notify(`"${g.name}" dihapus dari library (file game asli aman).`, "ok");
      await refreshGames();
    } catch (e) {
      notify(`Gagal menghapus game: ${e}`, "err");
    }
  };

  const handleRedetectGame = async (g: GameRecord) => {
    try {
      const [updated, detected] = await api.addGameFromFolder(g.installDir);
      if (selectedGame?.id === updated.id) {
        setSelectedGame(updated);
        setDetectedCtx(detected);
        setSaveCandidates(detected.saveFiles);
      }
      await refreshGames();
      notify(`Re-Detect berhasil: ${updated.name} → ${detected.engine}`, "ok");
    } catch (e) {
      notify(`Gagal re-detect game: ${e}`, "err");
    }
  };

  const handleLaunchGame = async (g: GameRecord, withLiveCheat = false) => {
    if (!g.exePath) {
      notify("Executable game tidak terdeteksi.", "err");
      return;
    }
    try {
      const res = await api.launchGameSmart(g.id, withLiveCheat);
      notify(res.message, "ok");
      await refreshGames();
      if (withLiveCheat && res.recommendedCheatTab) {
        setSelectedGame(g);
        setPreferredCheatTab(res.recommendedCheatTab);
        if (res.recommendedCheatTab === "memory") {
          if (res.spawnedPid && res.processName) {
            setAutoAttachTarget({
              pid: res.spawnedPid,
              name: res.processName,
            });
          } else if (res.processName) {
            setAutoFilterProcessName(res.processName);
          }
        }
        setPage("cheats");
      }
    } catch (e) {
      notify(`Gagal menjalankan game: ${e}`, "err");
    }
  };

  const handleBrowseLeProc = async () => {
    const picked = await api.pickExeFile("Pilih File LEProc.exe (Locale Emulator)");
    if (!picked) return;
    try {
      const st = await api.setLocaleEmulatorPath(picked);
      setLeStatus(st);
      notify(`Locale Emulator diatur ke: ${picked}`, "ok");
    } catch (e) {
      notify(String(e), "err");
    }
  };

  const openLaunchSettings = (g: GameRecord) => {
    setEditingLaunchGame(g);
    setEditArgs(g.launchArgs ?? "");
    setEditUseLe(g.useLocaleEmulator ?? false);
    setEditLeProfile(g.localeProfile ?? "");
    setEditNotes(g.notes ?? "");
  };

  const handleSaveLaunchSettings = async () => {
    if (!editingLaunchGame) return;
    try {
      await api.updateGameMeta({
        id: editingLaunchGame.id,
        launchArgs: editArgs,
        useLocaleEmulator: editUseLe,
        localeProfile: editLeProfile,
        notes: editNotes,
      });
      notify(`Pengaturan launch untuk "${editingLaunchGame.name}" disimpan.`, "ok");
      setEditingLaunchGame(null);
      await refreshGames();
    } catch (e) {
      notify(`Gagal menyimpan pengaturan launch: ${e}`, "err");
    }
  };

  const handleUnpackNw = async () => {
    if (!selectedGame) return;
    setNwBusy(true);
    try {
      await api.nwUnpack(selectedGame.installDir);
      const redetected = await api.detectGameFolder(selectedGame.installDir);
      setDetectedCtx(redetected);
      setSaveCandidates(redetected.saveFiles);
      notify(
        "Arsip .nw berhasil diekstrak! File asli disimpan aman sebagai *.nw.rinigtool.bak.",
        "ok"
      );
      await refreshGames();
    } catch (e) {
      notify(`Gagal unpack .nw: ${e}`, "err");
    } finally {
      setNwBusy(false);
    }
  };

  const handleRestoreNw = async () => {
    if (!selectedGame) return;
    setNwBusy(true);
    try {
      await api.nwRestore(selectedGame.installDir);
      const redetected = await api.detectGameFolder(selectedGame.installDir);
      setDetectedCtx(redetected);
      notify("Backup .nw asli berhasil dikembalikan!", "ok");
      await refreshGames();
    } catch (e) {
      notify(`Gagal restore .nw: ${e}`, "err");
    } finally {
      setNwBusy(false);
    }
  };

  return (
    <div className="relative flex h-screen w-screen overflow-hidden bg-[#0b0d12] text-slate-100">
      {/* Global Drag & Drop Overlay */}
      {draggingOver && (
        <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-cyan-950/70 backdrop-blur-xs">
          <div className="rounded-2xl border-2 border-dashed border-cyan-400 bg-[#0e141f]/95 px-10 py-8 text-center shadow-2xl">
            <Upload className="mx-auto h-10 w-10 text-cyan-400" />
            <div className="mt-3 text-base font-semibold text-cyan-100">
              {autoLaunchOnDrop
                ? "Lepas Game.exe / .nw untuk Auto-Detect, Jalankan & Live Cheat!"
                : "Lepas untuk Auto-Detect di RINIGTool"}
            </div>
            <div className="mt-1 text-xs text-cyan-300/80">
              {autoLaunchOnDrop
                ? "Mendukung Game.exe, package.nw / *.nw, folder game, maupun file save"
                : "Mendukung Game.exe, package.nw / *.nw, folder game, maupun file save (.rpgsave, .rmmzsave, .json, .sav)"}
            </div>
          </div>
        </div>
      )}

      {/* Compact Left Sidebar */}
      <aside className="flex w-56 shrink-0 flex-col border-r border-slate-800/90 bg-[#0e1118]">
        <div className="flex items-center gap-2.5 border-b border-slate-800/90 px-4 py-3.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-cyan-500/15 text-cyan-400 ring-1 ring-cyan-500/30">
            <Zap className="h-4 w-4" />
          </div>
          <div>
            <div className="text-sm font-bold tracking-wide text-slate-100">
              RINIGTool
            </div>
            <div className="font-mono text-[10px] text-slate-500">
              v{appInfo?.version ?? "1.0.1"} · Portable
            </div>
          </div>
        </div>

        <nav className="flex-1 space-y-1 p-2.5">
          {(
            [
              { id: "editor", label: "Save Editor", badge: "P1", icon: Wrench },
              { id: "cheats", label: "Live Cheat & Mem", badge: "LIVE", icon: Cpu },
              {
                id: "library",
                label: "Game Manager",
                badge: String(games.length),
                icon: Gamepad2,
              },
              { id: "backups", label: "Backups & Vault", icon: History },
            ] as const
          ).map((item) => {
            const Icon = item.icon;
            const active = page === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setPage(item.id)}
                className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-xs font-medium transition ${
                  active
                    ? "bg-cyan-500/15 text-cyan-300 ring-1 ring-cyan-500/25"
                    : "text-slate-400 hover:bg-slate-800/60 hover:text-slate-200"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {item.label}
                </span>
                {"badge" in item && item.badge && (
                  <span
                    className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${
                      item.badge === "LIVE"
                        ? "bg-violet-500/20 text-violet-300"
                        : "bg-slate-800 text-slate-400"
                    }`}
                  >
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        {/* Quick Actions */}
        <div className="space-y-1.5 border-t border-slate-800/90 p-2.5">
          <button
            onClick={handleOpenStandaloneSave}
            className="flex w-full items-center justify-center gap-1.5 rounded-md border border-cyan-500/30 bg-cyan-500/10 px-2.5 py-1.5 text-xs font-medium text-cyan-200 hover:bg-cyan-500/20"
          >
            <FileSearch className="h-3.5 w-3.5" /> Buka File Save
          </button>
          <button
            onClick={handleAddSingleGame}
            className="flex w-full items-center justify-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/60 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <FolderPlus className="h-3.5 w-3.5" /> Tambah Folder Game
          </button>
          <label
            className="mt-1.5 flex cursor-pointer items-center justify-between rounded-md border border-slate-800 bg-[#0b0d12] px-2.5 py-1.5 text-[11px] text-slate-300"
            title="Saat aktif, Drag & Drop Game.exe otomatis menjalankan game dan membuka panel Live Cheat secara otomatis"
          >
            <span className="truncate">Auto-Launch saat Drop</span>
            <input
              type="checkbox"
              checked={autoLaunchOnDrop}
              onChange={(e) => setAutoLaunchOnDrop(e.target.checked)}
              className="h-3.5 w-3.5 accent-cyan-500"
            />
          </label>
          <p className="pt-0.5 text-center text-[10px] text-slate-500">
            Drag &amp; Drop <code>Game.exe</code> / <code>.nw</code> → langsung main &amp; cheat!
          </p>
        </div>

        {/* Portable Status Footer */}
        <div className="border-t border-slate-800/90 px-3 py-2.5 text-[10px] text-slate-500">
          <div className="flex items-center gap-1.5 text-slate-400">
            <HardDrive className="h-3 w-3 text-emerald-400" /> 100% Portable Data
          </div>
          <div
            className="mt-0.5 truncate font-mono text-slate-500"
            title={appInfo?.portableDataDir}
          >
            {appInfo?.portableDataDir ?? "./data"}
          </div>
        </div>
      </aside>

      {/* Main Content Workspace */}
      <main className="relative flex flex-1 flex-col overflow-hidden">
        {/* Notification Toast */}
        {toast && (
          <div
            className={`fixed bottom-4 right-4 z-50 max-w-md rounded-lg border px-3.5 py-2.5 text-xs shadow-xl ${
              toast.tone === "ok"
                ? "border-emerald-500/40 bg-[#10211c] text-emerald-200"
                : "border-rose-500/40 bg-[#251218] text-rose-200"
            }`}
          >
            {toast.msg}
          </div>
        )}

        {/* PAGE 1: SAVE EDITOR (Priority 1) */}
        {page === "editor" && (
          <div className="flex h-full overflow-hidden">
            {/* Save Files Explorer Sub-pane */}
            <div className="flex w-64 shrink-0 flex-col border-r border-slate-800/80 bg-[#0f131b] p-3">
              <div className="flex items-center justify-between">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                  Target Save
                </h2>
                <div className="flex items-center gap-2">
                  {activeSavePath && (
                    <button
                      onClick={() => setSaveReloadNonce((n) => n + 1)}
                      className="text-slate-400 hover:text-cyan-300"
                      title="Muat ulang file save dari disk"
                    >
                      <RefreshCw className="h-3 w-3" />
                    </button>
                  )}
                  {(detectedCtx?.saveDir || activeSavePath) && (
                    <button
                      onClick={() =>
                        api.openInExplorer(
                          detectedCtx?.saveDir ?? activeSavePath!
                        )
                      }
                      className="text-slate-400 hover:text-amber-300"
                      title="Buka folder save di Explorer"
                    >
                      <FolderOpen className="h-3 w-3" />
                    </button>
                  )}
                  <button
                    onClick={handleOpenStandaloneSave}
                    className="text-[11px] text-cyan-400 hover:underline"
                  >
                    + File Lain
                  </button>
                </div>
              </div>

              {selectedGame ? (
                <div className="mt-2 rounded-lg border border-slate-800 bg-[#131823] p-2.5">
                  <div className="truncate text-xs font-semibold text-slate-100">
                    {selectedGame.name}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-1.5">
                    <span
                      className={`rounded border px-1.5 py-0.5 text-[10px] ${engineBadgeColor(
                        selectedGame.engine
                      )}`}
                    >
                      {selectedGame.engine}
                    </span>
                    {detectedCtx?.nwInfo && (
                      <span className="rounded border border-teal-500/35 bg-teal-500/15 px-1.5 py-0.5 font-mono text-[10px] text-teal-200">
                        .NW
                      </span>
                    )}
                  </div>
                  {detectedCtx?.nwInfo && (
                    <div className="mt-2 border-t border-slate-800 pt-2">
                      <div className="text-[10px] text-slate-400">
                        Arsip NW.js ({detectedCtx.nwInfo.entryCount} file ·{" "}
                        {(detectedCtx.nwInfo.sizeBytes / (1024 * 1024)).toFixed(1)}{" "}
                        MB)
                      </div>
                      <div className="mt-1.5 flex gap-1">
                        {!detectedCtx.nwInfo.isUnpacked ? (
                          <button
                            onClick={handleUnpackNw}
                            disabled={nwBusy}
                            className="inline-flex flex-1 items-center justify-center gap-1 rounded bg-teal-500/20 px-2 py-1 text-[10px] font-semibold text-teal-200 hover:bg-teal-500/30 disabled:opacity-50"
                          >
                            <PackageOpen className="h-3 w-3" />
                            {nwBusy ? "Extracting..." : "Unpack .nw (Auto-Backup)"}
                          </button>
                        ) : detectedCtx.nwInfo.hasBackup ? (
                          <button
                            onClick={handleRestoreNw}
                            disabled={nwBusy}
                            className="inline-flex flex-1 items-center justify-center gap-1 rounded bg-amber-500/20 px-2 py-1 text-[10px] font-semibold text-amber-200 hover:bg-amber-500/30 disabled:opacity-50"
                          >
                            <RotateCcw className="h-3 w-3" />
                            {nwBusy ? "Restoring..." : "Restore .nw Asli"}
                          </button>
                        ) : null}
                      </div>
                    </div>
                  )}
                </div>
              ) : (
                <div className="mt-2 rounded-lg border border-dashed border-slate-800 p-2.5 text-[11px] text-slate-500">
                  Drag &amp; drop <code>Game.exe</code>, <code>package.nw</code>, folder game, atau file save langsung ke jendela ini.
                </div>
              )}

              {/* Mode Switcher */}
              <div className="mt-3 grid grid-cols-4 gap-1 rounded-md bg-[#0b0d12] p-1 text-[10px]">
                {(
                  [
                    ["rpgm", "MV/MZ"],
                    ["rgss", "RGSS"],
                    ["unity", "Unity"],
                    ["gvas", "Unreal"],
                    ["godot", "Godot"],
                    ["wolf", "Wolf"],
                    ["universal", "Univ"],
                  ] as const
                ).map(([m, label]) => (
                  <button
                    key={m}
                    onClick={() => setEditorMode(m)}
                    className={`rounded py-1 font-medium ${
                      editorMode === m
                        ? "bg-slate-800 text-cyan-300"
                        : "text-slate-500 hover:text-slate-300"
                    }`}
                  >
                    {label}
                  </button>
                ))}
              </div>

              {/* Save Files List */}
              <div className="mt-3 flex-1 space-y-1 overflow-auto pr-0.5">
                {saveCandidates.length === 0 && !activeSavePath && (
                  <div className="py-4 text-center text-[11px] text-slate-500">
                    Belum ada file save yang dipilih.
                  </div>
                )}
                {saveCandidates.map((sf) => {
                  const isActive = activeSavePath === sf.path;
                  return (
                    <button
                      key={sf.path}
                      onClick={() => {
                        setActiveSavePath(sf.path);
                        setEditorMode(
                          inferEditorModeForFile(sf.path, selectedGame?.engine)
                        );
                      }}
                      className={`w-full rounded-md border px-2.5 py-2 text-left transition ${
                        isActive
                          ? "border-cyan-500/40 bg-cyan-500/10 text-cyan-100"
                          : "border-transparent bg-slate-900/40 text-slate-300 hover:bg-slate-800/60"
                      }`}
                    >
                      <div className="truncate text-xs font-medium">
                        {sf.fileName}
                      </div>
                      <div className="mt-0.5 flex justify-between font-mono text-[10px] text-slate-500">
                        <span>{sf.formatHint}</span>
                        <span>{(sf.sizeBytes / 1024).toFixed(1)} KB</span>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Active Editor Canvas */}
            <div className="flex-1 overflow-hidden p-4" key={`${activeSavePath ?? "none"}-${saveReloadNonce}`}>
              {editorMode === "unity" && detectedCtx?.unityInfo && selectedGame ? (
                <UnityEditor
                  installDir={selectedGame.installDir}
                  unityInfo={detectedCtx.unityInfo}
                  saveFiles={saveCandidates}
                  onOpenSaveFile={(path) => {
                    setActiveSavePath(path);
                    setEditorMode("universal");
                  }}
                  onNotify={notify}
                />
              ) : editorMode === "godot" ? (
                <GodotEditor
                  savePath={activeSavePath}
                  gameNameHint={selectedGame?.name}
                  gameId={selectedGame?.id}
                  onSelectFile={(path) => {
                    setActiveSavePath(path);
                    if (path.toLowerCase().endsWith(".json")) {
                      setEditorMode("universal");
                    }
                  }}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : activeSavePath && editorMode === "rpgm" ? (
                <RpgmEditor
                  savePath={activeSavePath}
                  installDir={selectedGame?.installDir}
                  gameId={selectedGame?.id}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : activeSavePath && editorMode === "rgss" ? (
                <RgssEditor
                  savePath={activeSavePath}
                  gameId={selectedGame?.id}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : activeSavePath && editorMode === "gvas" ? (
                <GvasEditor
                  savePath={activeSavePath}
                  gameId={selectedGame?.id}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : activeSavePath && editorMode === "wolf" ? (
                <WolfRpgEditor
                  savePath={activeSavePath}
                  gameId={selectedGame?.id}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : activeSavePath ? (
                <UniversalEditor
                  savePath={activeSavePath}
                  gameId={selectedGame?.id}
                  onNotify={notify}
                  onBackupCreated={() => setBackupRefresh((n) => n + 1)}
                />
              ) : (
                <div className="flex h-full flex-col items-center justify-center text-center">
                  <div className="max-w-md rounded-2xl border border-slate-800 bg-[#121620] p-8">
                    <Wrench className="mx-auto h-8 w-8 text-cyan-400" />
                    <h2 className="mt-3 text-base font-semibold text-slate-100">
                      RINIGTool Save Editor
                    </h2>
                    <p className="mt-1.5 text-xs leading-relaxed text-slate-400">
                      Tarik &amp; lepas (<strong>Drag &amp; Drop</strong>) file{" "}
                      <code>Game.exe</code>, folder game, atau file save langsung ke sini — atau gunakan tombol di bawah.
                    </p>
                    <div className="mt-5 flex flex-wrap justify-center gap-2">
                      <button
                        onClick={handleOpenStandaloneSave}
                        className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3.5 py-2 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
                      >
                        <FileSearch className="h-3.5 w-3.5" /> Buka File Save
                      </button>
                      <button
                        onClick={handleAddSingleGame}
                        className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800 px-3.5 py-2 text-xs text-slate-200 hover:bg-slate-700"
                      >
                        <FolderPlus className="h-3.5 w-3.5" /> Deteksi Folder Game
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* PAGE 2: LIVE CHEAT & MEMORY SCANNER */}
        {page === "cheats" && (
          <LiveCheatsPanel
            games={games}
            selectedGame={selectedGame}
            initialTab={preferredCheatTab}
            autoAttachTarget={autoAttachTarget}
            autoFilterProcessName={autoFilterProcessName}
            onAutoAttachHandled={() => setAutoAttachTarget(null)}
            onAutoFilterHandled={() => setAutoFilterProcessName(null)}
            onNotify={notify}
          />
        )}

        {/* PAGE 3: GAME MANAGER (Hybrid Cards + Filters) */}
        {page === "library" && (
          <GameManagerView
            games={games}
            leStatus={leStatus}
            scanning={scanning}
            engineBadgeColor={engineBadgeColor}
            onAddSingleGame={handleAddSingleGame}
            onScanRootFolder={handleScanRootFolder}
            onBrowseLeProc={handleBrowseLeProc}
            onToggleFavorite={handleToggleFavorite}
            onAddTag={handleAddTag}
            onLaunchGame={handleLaunchGame}
            onOpenEditor={openGameInEditor}
            onRedetectGame={handleRedetectGame}
            onOpenLaunchSettings={openLaunchSettings}
            onOpenInExplorer={(dir) => api.openInExplorer(dir)}
            onDeleteGame={handleDeleteGame}
          />
        )}

        {/* PAGE 4: BACKUPS & SNAPSHOTS */}
        {page === "backups" && (
          <div className="h-full overflow-hidden p-4">
            <BackupsPanel
              refreshSignal={backupRefresh}
              backupsDir={appInfo?.backupsDir}
              onNotify={notify}
            />
          </div>
        )}

        {/* Phase 3: Launch Settings Modal (Custom Args + Locale Emulator) */}
        {editingLaunchGame && (
          <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-xs">
            <div className="w-full max-w-md rounded-xl border border-slate-700 bg-[#121620] p-4 shadow-2xl">
              <h3 className="text-sm font-semibold text-slate-100">
                Launch Settings — {editingLaunchGame.name}
              </h3>
              <p className="mt-0.5 truncate font-mono text-[10px] text-slate-500">
                {editingLaunchGame.exePath ?? editingLaunchGame.installDir}
              </p>

              <div className="mt-3 space-y-3 text-xs">
                <div>
                  <label className="block font-medium text-slate-300">
                    Custom Launch Arguments
                  </label>
                  <input
                    value={editArgs}
                    onChange={(e) => setEditArgs(e.target.value)}
                    placeholder="Contoh: -windowed -screen-width 1280"
                    className="mt-1 w-full rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-xs text-cyan-200 focus:border-cyan-500 focus:outline-none"
                  />
                </div>

                <div className="rounded-lg border border-slate-800 bg-[#0d1017] p-3">
                  <label className="flex cursor-pointer items-center justify-between gap-2">
                    <div>
                      <div className="font-medium text-slate-200">
                        Jalankan via Locale Emulator (JP / CN)
                      </div>
                      <div className="text-[11px] text-slate-500">
                        Mencegah teks berantakan (mojibake) pada game Jepang/Mandarin
                      </div>
                    </div>
                    <input
                      type="checkbox"
                      checked={editUseLe}
                      onChange={(e) => setEditUseLe(e.target.checked)}
                      className="h-4 w-4 accent-cyan-500"
                    />
                  </label>

                  {editUseLe && (
                    <div className="mt-2.5">
                      <label className="block text-[11px] text-slate-400">
                        LE Profile GUID / Nama (opsional — kosongkan untuk default JP)
                      </label>
                      <input
                        value={editLeProfile}
                        onChange={(e) => setEditLeProfile(e.target.value)}
                        placeholder="Kosong = -run (default Locale Emulator)"
                        className="mt-1 w-full rounded border border-slate-700 bg-[#121620] px-2 py-1 font-mono text-xs text-slate-200"
                      />
                    </div>
                  )}
                </div>

                <div>
                  <label className="block font-medium text-slate-300">
                    Catatan Pribadi
                  </label>
                  <textarea
                    rows={2}
                    value={editNotes}
                    onChange={(e) => setEditNotes(e.target.value)}
                    placeholder="Misal: pakai save slot 3, password arsip, dll."
                    className="mt-1 w-full resize-none rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
                  />
                </div>
              </div>

              <div className="mt-4 flex justify-end gap-2">
                <button
                  onClick={() => setEditingLaunchGame(null)}
                  className="rounded-md border border-slate-700 px-3 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
                >
                  Batal
                </button>
                <button
                  onClick={handleSaveLaunchSettings}
                  className="rounded-md bg-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
                >
                  Simpan Pengaturan
                </button>
              </div>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
