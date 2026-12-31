import { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  Crosshair,
  FolderDown,
  Gauge,
  Keyboard,
  Lock,
  Pause,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  Search,
  Trash2,
  Undo2,
  Unlock,
  Unplug,
} from "lucide-react";
import { api } from "../api";
import type {
  CheatTableFile,
  GameRecord,
  HotkeyConfig,
  PointerChainResult,
  ProcessInfo,
  ScanMode,
  ScanResponse,
  ValueType,
  WatchEntry,
} from "../types";

interface Props {
  selectedGame: GameRecord | null;
  autoAttachTarget?: { pid: number; name: string } | null;
  autoFilterProcessName?: string | null;
  onAutoAttachHandled?: () => void;
  onAutoFilterHandled?: () => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function MemoryScannerView({
  selectedGame,
  autoAttachTarget = null,
  autoFilterProcessName = null,
  onAutoAttachHandled,
  onAutoFilterHandled,
  onNotify,
}: Props) {
  // 1. Universal Memory Scanner State
  // ============================================================================
  const [processes, setProcesses] = useState<ProcessInfo[]>([]);
  const [procFilter, setProcFilter] = useState("");
  const [attached, setAttached] = useState<ProcessInfo | null>(null);
  const [valueType, setValueType] = useState<ValueType>("i32");
  const [scanMode, setScanMode] = useState<ScanMode>("exact");
  const [scanValue, setScanValue] = useState("");
  const [scanValueMax, setScanValueMax] = useState("");
  const [scanRes, setScanRes] = useState<ScanResponse | null>(null);
  const [scanning, setScanning] = useState(false);
  const [autoRefresh, setAutoRefresh] = useState(true);
  const [speedRate, setSpeedRate] = useState<number>(1.0);
  const [hotkeys, setHotkeys] = useState<HotkeyConfig>({
    enabled: false,
    pauseKey: "F6",
    slowKey: "F7",
    freezeKey: "F8",
  });
  const [resultsView, setResultsView] = useState<"scan" | "pointer">("scan");
  const [ptrTargetAddr, setPtrTargetAddr] = useState("");
  const [ptrMaxOffset, setPtrMaxOffset] = useState<number>(0x1000);
  const [ptrMaxDepth, setPtrMaxDepth] = useState<number>(2);
  const [ptrScanning, setPtrScanning] = useState(false);
  const [ptrResults, setPtrResults] = useState<PointerChainResult[]>([]);
  const [watchlist, setWatchlist] = useState<WatchEntry[]>([]);
  const [cheatTables, setCheatTables] = useState<CheatTableFile[]>([]);
  const [tableName, setTableName] = useState("");
  const [editingWatchVal, setEditingWatchVal] = useState<{
    id: string;
    value: string;
  } | null>(null);
  const [editingWatchLabel, setEditingWatchLabel] = useState<{
    id: string;
    value: string;
  } | null>(null);
  const [canUndoWrite, setCanUndoWrite] = useState(false);
  const [batchWriteVal, setBatchWriteVal] = useState("99999");
  const [showManualAdd, setShowManualAdd] = useState(false);
  const [manualLabel, setManualLabel] = useState("");
  const [manualAddr, setManualAddr] = useState("");
  const [manualVal, setManualVal] = useState("0");
  const scanTotalRef = useRef<number>(0);
  const isUnknownSnapRef = useRef<boolean>(false);

  useEffect(() => {
    scanTotalRef.current = scanRes?.totalMatches ?? 0;
    isUnknownSnapRef.current = scanRes?.isUnknownSnapshot ?? false;
  }, [scanRes]);

  const loadProcesses = async () => {
    try {
      const list = await api.memListProcesses();
      setProcesses(list);
    } catch (e) {
      onNotify(`Gagal memuat daftar proses: ${e}`, "err");
    }
  };

  const loadTables = async () => {
    try {
      const list = await api.memListCheatTables();
      setCheatTables(list);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    loadProcesses();
    loadTables();
    // Restore active Rust MemoryScanner state after tab switches
    api
      .memGetState()
      .then((snap) => {
        if (snap.attachedPid && snap.attachedName) {
          setAttached({
            pid: snap.attachedPid,
            name: snap.attachedName,
            memoryMb: 0,
          });
          setTableName((prev) =>
            prev || snap.attachedName!.replace(/\.exe$/i, "")
          );
        }
        setValueType(snap.valueType);
        setWatchlist(snap.watchlist);
        setScanRes(snap.scanResponse);
        setCanUndoWrite(snap.canUndoWrite);
        setSpeedRate(snap.speedRate ?? 1.0);
        if (snap.hotkeys) setHotkeys(snap.hotkeys);
        if (snap.pointerResults) setPtrResults(snap.pointerResults);
      })
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Pre-filter process list when game launched via Locale Emulator or Bakin wrapper (no direct PID)
  useEffect(() => {
    if (!autoFilterProcessName) return;
    setProcFilter(autoFilterProcessName.replace(/\.exe$/i, ""));
    const t1 = window.setTimeout(() => {
      loadProcesses();
    }, 900);
    const t2 = window.setTimeout(() => {
      loadProcesses();
      onAutoFilterHandled?.();
    }, 2400);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoFilterProcessName]);

  // Auto-attach Memory Scanner when a non-RPGM game is launched via Drag & Drop or Play+Cheat
  useEffect(() => {
    if (!autoAttachTarget) return;
    const target = autoAttachTarget;
    const timer = window.setTimeout(async () => {
      try {
        await api.memAttach(target.pid, target.name);
        setAttached({ pid: target.pid, name: target.name, memoryMb: 0 });
        setScanRes(null);
        setTableName(target.name.replace(/\.exe$/i, ""));
        // Auto-select optimal memory type based on detected game engine
        const eng = selectedGame?.engine.toLowerCase() ?? "";
        if (
          eng.includes("vx ace") ||
          eng.includes("maker vx") ||
          eng.includes("maker xp")
        ) {
          setValueType("rgss");
        } else if (
          eng.includes("gamemaker") ||
          eng.includes("nw.js") ||
          eng.includes("tyrano") ||
          eng.includes("electron") ||
          eng.includes("löve2d")
        ) {
          setValueType("f64");
        }
        await loadProcesses();
        onNotify(
          `Auto-Attach Memory Scanner berhasil ke ${target.name} (PID ${target.pid})!`,
          "ok"
        );
      } catch {
        // Process may use a launcher wrapper; refresh process list so user sees it immediately
        await loadProcesses();
      } finally {
        onAutoAttachHandled?.();
      }
    }, 800);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoAttachTarget]);

  // Auto-refresh live memory values (1s interval, stable — never tears down on tick)
  useEffect(() => {
    if (!attached || !autoRefresh) return;
    const timer = window.setInterval(async () => {
      try {
        const wl = await api.memRefreshWatchlist();
        setWatchlist(wl);
        if (hotkeys.enabled) {
          const snap = await api.memGetState();
          setSpeedRate(snap.speedRate ?? 1.0);
        }
        if (
          !isUnknownSnapRef.current &&
          scanTotalRef.current > 0 &&
          scanTotalRef.current <= 2000
        ) {
          const refreshed = await api.memRefreshResults();
          setScanRes(refreshed);
        }
      } catch {
        // ignore transient read errors
      }
    }, 1000);
    return () => window.clearInterval(timer);
  }, [attached, autoRefresh, hotkeys.enabled]);

  const filteredProcesses = useMemo(() => {
    const q = procFilter.trim().toLowerCase();
    if (!q) return processes.slice(0, 80);
    return processes
      .filter(
        (p) =>
          p.name.toLowerCase().includes(q) || String(p.pid).includes(q)
      )
      .slice(0, 80);
  }, [processes, procFilter]);

  const handleAttach = async (proc: ProcessInfo) => {
    try {
      await api.memAttach(proc.pid, proc.name);
      setAttached(proc);
      setScanRes(null);
      setCanUndoWrite(false);
      setSpeedRate(1.0);
      setTableName(proc.name.replace(/\.exe$/i, ""));
      onNotify(`Terhubung ke ${proc.name} (PID ${proc.pid}).`, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleDetach = async () => {
    await api.memDetach();
    setAttached(null);
    setScanRes(null);
    setCanUndoWrite(false);
    setSpeedRate(1.0);
    onNotify("Detached dari proses game.", "ok");
  };

  const handleSetSpeedRate = async (rate: number) => {
    if (!attached) return;
    try {
      const actual = await api.memSetSpeedRate(rate);
      setSpeedRate(actual);
      if (actual <= 0.01) {
        onNotify(`Proses ${attached.name} dijeda (Paused 0x).`, "ok");
      } else if (actual >= 0.99) {
        onNotify(`Kecepatan proses ${attached.name} kembali Normal (1x).`, "ok");
      } else {
        onNotify(`Slow-Motion aktif (${actual}x) pada ${attached.name}.`, "ok");
      }
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleFirstScan = async () => {
    if (!attached) return;
    if (scanMode !== "unknowninitial" && !scanValue.trim()) {
      onNotify("Masukkan nilai target untuk First Scan.", "err");
      return;
    }
    if (scanMode === "between" && !scanValueMax.trim()) {
      onNotify("Masukkan nilai Max untuk mode Between.", "err");
      return;
    }
    setScanning(true);
    try {
      const res = await api.memFirstScan(
        valueType,
        scanMode,
        scanMode === "unknowninitial" ? "" : scanValue,
        scanMode === "between" ? scanValueMax : null
      );
      setScanRes(res);
      if (res.isUnknownSnapshot) {
        setScanMode("decreased");
        onNotify(
          `Snapshot Unknown Initial berhasil (${res.snapshotMb ?? 0} MB). Ubah nilai di game lalu klik Next Scan!`,
          "ok"
        );
      } else {
        onNotify(
          `First Scan selesai: ${res.totalMatches.toLocaleString()} alamat cocok.`,
          "ok"
        );
      }
    } catch (e) {
      onNotify(`First Scan gagal: ${e}`, "err");
    } finally {
      setScanning(false);
    }
  };

  const handleNextScan = async () => {
    if (!attached || !scanRes) return;
    setScanning(true);
    try {
      const res = await api.memNextScan(
        scanMode,
        scanValue.trim() ? scanValue : null,
        scanMode === "between" && scanValueMax.trim() ? scanValueMax : null
      );
      setScanRes(res);
      onNotify(`Next Scan: tersisa ${res.totalMatches.toLocaleString()} alamat.`, "ok");
    } catch (e) {
      onNotify(`Next Scan gagal: ${e}`, "err");
    } finally {
      setScanning(false);
    }
  };

  const handleResetScan = async () => {
    await api.memResetScan();
    setScanRes(null);
  };

  const handleAddWatch = async (addr: string, val: string) => {
    try {
      const updated = await api.memAddWatch("", addr, valueType, val);
      setWatchlist(updated);
      onNotify(`Alamat ${addr} ditambahkan ke Watchlist.`, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleWriteWatch = async (w: WatchEntry, newVal: string) => {
    try {
      const updated = await api.memWriteWatch(w.id, newVal);
      setCanUndoWrite(true);
      setWatchlist(updated);
      onNotify(`Nilai ${w.label} diubah ke ${newVal}.`, "ok");
    } catch (e) {
      onNotify(`Gagal menulis memori: ${e}`, "err");
    }
  };

  const handleWriteAllMatches = async (overrideVal?: string) => {
    const val = (overrideVal ?? batchWriteVal).trim();
    if (!val) {
      onNotify("Isi nilai target terlebih dahulu.", "err");
      return;
    }
    try {
      const count = await api.memWriteAllMatches(val);
      setCanUndoWrite(true);
      const refreshed = await api.memRefreshResults();
      setScanRes(refreshed);
      onNotify(
        `Berhasil menulis ${val} ke ${count} alamat (klik Undo jika salah alamat).`,
        "ok"
      );
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleUndoLastWrite = async () => {
    try {
      const msg = await api.memUndoLastWrite();
      setCanUndoWrite(false);
      const wl = await api.memRefreshWatchlist();
      setWatchlist(wl);
      if (scanTotalRef.current > 0 && scanTotalRef.current <= 2000) {
        const refreshed = await api.memRefreshResults();
        setScanRes(refreshed);
      }
      onNotify(msg, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleAddManualWatch = async () => {
    if (!manualAddr.trim()) {
      onNotify("Masukkan alamat hex (misal: 0x7FF6A1B2C3D4).", "err");
      return;
    }
    try {
      const updated = await api.memAddWatch(
        manualLabel.trim(),
        manualAddr.trim(),
        valueType,
        manualVal.trim() || "0"
      );
      setWatchlist(updated);
      setManualLabel("");
      setManualAddr("");
      setManualVal("0");
      setShowManualAdd(false);
      onNotify("Alamat manual ditambahkan ke Watchlist.", "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleToggleFreeze = async (w: WatchEntry) => {
    try {
      const updated = await api.memUpdateWatch({
        id: w.id,
        frozen: !w.frozen,
        freezeValue: w.freezeValue || w.currentValue,
      });
      setWatchlist(updated);
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleSaveTable = async () => {
    if (!tableName.trim()) {
      onNotify("Isi nama Cheat Table dulu.", "err");
      return;
    }
    try {
      await api.memSaveCheatTable(tableName);
      onNotify(`Cheat Table "${tableName}" disimpan di folder portable.`, "ok");
      await loadTables();
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleUpdateHotkeys = async (patch: Partial<HotkeyConfig>) => {
    const next = { ...hotkeys, ...patch };
    try {
      const saved = await api.memSetHotkeys(next);
      setHotkeys(saved);
      if ("enabled" in patch) {
        onNotify(
          saved.enabled
            ? `Global Hotkeys AKTIF (${saved.pauseKey}=Pause, ${saved.slowKey}=Slow 0.5x, ${saved.freezeKey}=Freeze All).`
            : "Global Hotkeys dimatikan.",
          "ok"
        );
      }
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleScanPointers = async () => {
    if (!attached) return;
    if (!ptrTargetAddr.trim()) {
      onNotify("Masukkan alamat hex target (atau klik tombol Ptr di hasil scan).", "err");
      return;
    }
    setPtrScanning(true);
    try {
      const found = await api.memScanPointers(
        ptrTargetAddr.trim(),
        ptrMaxOffset,
        ptrMaxDepth
      );
      setPtrResults(found);
      onNotify(
        `Pointer Scan selesai: ditemukan ${found.length} rantai pointer permanen.`,
        "ok"
      );
    } catch (e) {
      onNotify(`Pointer Scan gagal: ${e}`, "err");
    } finally {
      setPtrScanning(false);
    }
  };

  const handleRescanPointers = async () => {
    if (!attached || ptrResults.length === 0) return;
    if (!ptrTargetAddr.trim()) {
      onNotify("Masukkan alamat hex baru (setelah restart game/pindah map) untuk Rescan.", "err");
      return;
    }
    setPtrScanning(true);
    try {
      const survivors = await api.memRescanPointers(ptrTargetAddr.trim());
      setPtrResults(survivors);
      onNotify(
        `Rescan Pointer selesai: tersisa ${survivors.length} pointer stabil.`,
        "ok"
      );
    } catch (e) {
      onNotify(`Rescan Pointer gagal: ${e}`, "err");
    } finally {
      setPtrScanning(false);
    }
  };

  const handleAddPointerWatch = async (p: PointerChainResult) => {
    try {
      const updated = await api.memAddPointerWatch({
        label: p.displayChain,
        moduleName: p.moduleName,
        baseOffset: p.baseOffset,
        offsets: p.offsets,
        valueType,
        initialValue: "0",
      });
      setWatchlist(updated);
      const refreshed = await api.memRefreshWatchlist();
      setWatchlist(refreshed);
      onNotify(`Pointer permanen ditambahkan ke Watchlist!`, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleLoadTable = async (name: string) => {
    try {
      const entries = await api.memLoadCheatTable(name);
      setWatchlist(entries);
      setTableName(name);
      if (attached) {
        const refreshed = await api.memRefreshWatchlist();
        setWatchlist(refreshed);
      }
      onNotify(`Cheat Table "${name}" dimuat (${entries.length} alamat).`, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  return (
        <div className="grid flex-1 grid-cols-1 gap-4 overflow-hidden lg:grid-cols-12">
          {/* Left Column: Process Picker + Cheat Tables */}
          <div className="flex flex-col gap-3 overflow-hidden lg:col-span-4">
            {/* Attached Status / Process List */}
            <div className="flex flex-1 flex-col overflow-hidden rounded-lg border border-slate-800 bg-[#121620] p-3">
              <div className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  Target Proses Game
                </h3>
                <button
                  onClick={loadProcesses}
                  className="inline-flex items-center gap-1 text-[11px] text-cyan-400 hover:underline"
                >
                  <RefreshCw className="h-3 w-3" /> Refresh
                </button>
              </div>

              {attached ? (
                <div className="mt-2 space-y-2 rounded-lg border border-emerald-500/35 bg-emerald-950/25 p-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0">
                      <div className="truncate text-xs font-semibold text-emerald-200">
                        {attached.name}
                      </div>
                      <div className="font-mono text-[10px] text-emerald-400/80">
                        PID {attached.pid} · {attached.memoryMb} MB
                      </div>
                    </div>
                    <button
                      onClick={handleDetach}
                      className="inline-flex items-center gap-1 rounded bg-rose-500/20 px-2 py-1 text-[11px] text-rose-200 hover:bg-rose-500/30"
                    >
                      <Unplug className="h-3 w-3" /> Detach
                    </button>
                  </div>

                  {/* Universal Win32 Pause & Slow-Motion Speed Control (Zero-DLL, AV-Safe) */}
                  <div
                    className="border-t border-emerald-500/20 pt-2"
                    title="Kontrol eksekusi proses native Win32 tanpa inject DLL (aman dari antivirus, otomatis resume saat Detach/Tutup)"
                  >
                    <div className="flex items-center justify-between text-[10px] text-slate-300">
                      <span className="inline-flex items-center gap-1 font-medium">
                        <Gauge className="h-3 w-3 text-cyan-400" /> Speed / Pause Universal
                      </span>
                      <span className="font-mono text-amber-300">
                        {speedRate <= 0.01
                          ? "PAUSED"
                          : speedRate >= 0.99
                          ? "1.0x"
                          : `${speedRate}x`}
                      </span>
                    </div>
                    <div className="mt-1 grid grid-cols-5 gap-1">
                      {(
                        [
                          [0, "0x"],
                          [0.25, "0.25x"],
                          [0.5, "0.5x"],
                          [0.75, "0.75x"],
                          [1.0, "1x"],
                        ] as const
                      ).map(([rate, lbl]) => {
                        const active = Math.abs(speedRate - rate) < 0.05;
                        return (
                          <button
                            key={lbl}
                            onClick={() => handleSetSpeedRate(rate)}
                            className={`inline-flex items-center justify-center gap-0.5 rounded py-1 font-mono text-[10px] font-semibold transition ${
                              active
                                ? rate === 0
                                  ? "bg-rose-500 text-white"
                                  : rate < 1
                                  ? "bg-amber-400 text-slate-950"
                                  : "bg-emerald-400 text-slate-950"
                                : "bg-slate-900/80 text-slate-300 hover:bg-slate-800"
                            }`}
                          >
                            {rate === 0 && <Pause className="h-2.5 w-2.5" />}
                            {lbl}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  {/* Global In-Game Hotkeys */}
                  <div className="border-t border-emerald-500/20 pt-2">
                    <label className="flex cursor-pointer items-center justify-between text-[10px] text-slate-300">
                      <span className="inline-flex items-center gap-1 font-medium">
                        <Keyboard className="h-3 w-3 text-violet-400" /> Global Hotkeys (In-Game)
                      </span>
                      <input
                        type="checkbox"
                        checked={hotkeys.enabled}
                        onChange={(e) =>
                          handleUpdateHotkeys({ enabled: e.target.checked })
                        }
                        className="h-3.5 w-3.5 accent-violet-500"
                      />
                    </label>
                    <div className="mt-1 grid grid-cols-3 gap-1 text-[10px]">
                      {(
                        [
                          ["pauseKey", "Pause"],
                          ["slowKey", "Slow 0.5x"],
                          ["freezeKey", "Freeze All"],
                        ] as const
                      ).map(([field, lbl]) => (
                        <div
                          key={field}
                          className="flex flex-col rounded bg-slate-900/75 px-1.5 py-1"
                        >
                          <span className="text-[9px] text-slate-500">{lbl}</span>
                          <select
                            value={hotkeys[field]}
                            onChange={(e) =>
                              handleUpdateHotkeys({ [field]: e.target.value })
                            }
                            className="mt-0.5 bg-transparent font-mono text-[10px] font-semibold text-violet-300 focus:outline-none"
                          >
                            {[
                              "F5",
                              "F6",
                              "F7",
                              "F8",
                              "F9",
                              "F10",
                              "F11",
                              "F12",
                              "PAUSE",
                              "INSERT",
                              "HOME",
                              "END",
                            ].map((k) => (
                              <option key={k} value={k} className="bg-[#0e1118]">
                                {k}
                              </option>
                            ))}
                          </select>
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              ) : (
                <div className="mt-2 text-[11px] text-slate-500">
                  Pilih proses game yang sedang berjalan (Unity, Unreal, Indie, dll.) lalu klik Attach.
                </div>
              )}

              <div className="relative mt-2">
                <Search className="absolute left-2.5 top-1.5 h-3.5 w-3.5 text-slate-500" />
                <input
                  value={procFilter}
                  onChange={(e) => setProcFilter(e.target.value)}
                  placeholder="Cari nama proses .exe atau PID..."
                  className="w-full rounded border border-slate-800 bg-[#0b0d12] py-1 pl-8 pr-2.5 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
                />
              </div>

              <div className="mt-2 flex-1 space-y-1 overflow-auto pr-0.5">
                {filteredProcesses.map((p) => (
                  <button
                    key={p.pid}
                    onClick={() => handleAttach(p)}
                    className={`flex w-full items-center justify-between rounded px-2 py-1.5 text-left text-xs transition ${
                      attached?.pid === p.pid
                        ? "bg-cyan-500/15 text-cyan-200"
                        : "hover:bg-slate-800/60 text-slate-300"
                    }`}
                  >
                    <span className="truncate font-mono text-[11px]">{p.name}</span>
                    <span className="ml-2 shrink-0 font-mono text-[10px] text-slate-500">
                      {p.memoryMb > 0 ? `${p.memoryMb} MB` : `PID ${p.pid}`}
                    </span>
                  </button>
                ))}
              </div>
            </div>

            {/* Portable Cheat Tables */}
            <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
              <div className="flex items-center justify-between">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  Cheat Tables Portable
                </h3>
                <span className="font-mono text-[10px] text-slate-500">
                  data/cheat_tables/
                </span>
              </div>
              <div className="mt-2 flex gap-1.5">
                <input
                  value={tableName}
                  onChange={(e) => setTableName(e.target.value)}
                  placeholder="Nama table (misal: HollowKnight)"
                  className="flex-1 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 text-xs text-slate-200"
                />
                <button
                  onClick={handleSaveTable}
                  className="inline-flex items-center gap-1 rounded bg-cyan-500/20 px-2.5 py-1 text-xs font-medium text-cyan-200 hover:bg-cyan-500/30"
                >
                  <Save className="h-3 w-3" /> Simpan
                </button>
              </div>
              {cheatTables.length > 0 && (
                <div className="mt-2 max-h-28 space-y-1 overflow-auto">
                  {cheatTables.map((t) => (
                    <div
                      key={t.name}
                      className="flex items-center justify-between rounded bg-[#0d1017] px-2 py-1 text-xs"
                    >
                      <button
                        onClick={() => handleLoadTable(t.name)}
                        className="flex items-center gap-1.5 truncate text-slate-200 hover:text-cyan-300"
                      >
                        <FolderDown className="h-3 w-3 text-cyan-400" />
                        <span className="truncate">{t.name}</span>
                        <span className="font-mono text-[10px] text-slate-500">
                          ({t.entries.length})
                        </span>
                      </button>
                      <button
                        onClick={async () => {
                          await api.memDeleteCheatTable(t.name);
                          await loadTables();
                        }}
                        className="text-slate-600 hover:text-rose-400"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>

          {/* Right Column: Scanner Controls + Results + Watchlist Freezer */}
          <div className="flex flex-col gap-3 overflow-hidden lg:col-span-8">
            {/* Scan Controls */}
            <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
              <div className="flex flex-wrap items-center gap-2">
                <select
                  value={valueType}
                  onChange={(e) => {
                    const nextType = e.target.value as ValueType;
                    setValueType(nextType);
                    if (
                      (nextType === "utf8" || nextType === "utf16" || nextType === "aob") &&
                      scanMode !== "exact"
                    ) {
                      setScanMode("exact");
                    }
                  }}
                  disabled={!!scanRes}
                  className="rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-slate-200 disabled:opacity-50"
                >
                  <option value="i32">Int32 (4 bytes)</option>
                  <option value="f32">Float (4 bytes)</option>
                  <option value="f64">Double (JS / GM / Lua)</option>
                  <option value="rgss">RGSS 2n+1 (XP/VX/Ace)</option>
                  <option value="xori32">XOR Int32 (Unity Obscured)</option>
                  <option value="i64">Int64 (8 bytes)</option>
                  <option value="u8">Byte (1 byte)</option>
                  <option value="utf8">String (UTF-8)</option>
                  <option value="utf16">String (UTF-16)</option>
                  <option value="aob">AoB (Hex ??)</option>
                </select>

                <select
                  value={scanMode}
                  onChange={(e) => setScanMode(e.target.value as ScanMode)}
                  className="rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 text-xs text-slate-200"
                >
                  <option value="exact">
                    {valueType === "aob" ? "Pattern Match" : "Exact Value"}
                  </option>
                  {!scanRes &&
                    valueType !== "utf8" &&
                    valueType !== "utf16" &&
                    valueType !== "aob" && (
                      <option value="unknowninitial">Unknown Initial</option>
                    )}
                  {valueType !== "utf8" &&
                    valueType !== "utf16" &&
                    valueType !== "aob" && (
                      <>
                        <option value="between">Between (Min..Max)</option>
                        <option value="increased">Increased</option>
                        <option value="decreased">Decreased</option>
                        <option value="greaterthan">Greater Than</option>
                        <option value="lessthan">Less Than</option>
                      </>
                    )}
                  <option value="changed">Changed</option>
                  <option value="unchanged">Unchanged</option>
                </select>

                {scanMode !== "unknowninitial" && (
                  <input
                    value={scanValue}
                    onChange={(e) => setScanValue(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        if (scanRes) handleNextScan();
                        else handleFirstScan();
                      }
                    }}
                    placeholder={
                      valueType === "aob"
                        ? "Hex AoB (misal: 48 8B ?? 00)"
                        : valueType === "utf8" || valueType === "utf16"
                        ? "Teks (misal: Hero / Gold)"
                        : scanMode === "between"
                        ? "Min (misal: 50)"
                        : "Nilai (misal HP/Gold: 100)"
                    }
                    className="min-w-[130px] flex-1 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-xs text-cyan-200 focus:border-cyan-500 focus:outline-none"
                  />
                )}

                {scanMode === "between" && (
                  <input
                    value={scanValueMax}
                    onChange={(e) => setScanValueMax(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        if (scanRes) handleNextScan();
                        else handleFirstScan();
                      }
                    }}
                    placeholder="Max (misal: 100)"
                    className="w-28 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-xs text-cyan-200 focus:border-cyan-500 focus:outline-none"
                  />
                )}

                {!scanRes ? (
                  <button
                    onClick={handleFirstScan}
                    disabled={!attached || scanning}
                    className="rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
                  >
                    {scanning ? "Scanning..." : "First Scan"}
                  </button>
                ) : (
                  <>
                    <button
                      onClick={handleNextScan}
                      disabled={scanning}
                      className="rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
                    >
                      {scanning ? "Filtering..." : "Next Scan"}
                    </button>
                    <button
                      onClick={handleResetScan}
                      className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
                    >
                      <RotateCcw className="h-3.5 w-3.5" /> New Scan
                    </button>
                  </>
                )}

                <div className="ml-auto flex items-center gap-1.5">
                  {canUndoWrite && (
                    <button
                      onClick={handleUndoLastWrite}
                      className="inline-flex items-center gap-1 rounded border border-amber-500/40 bg-amber-500/15 px-2 py-1 text-[11px] font-semibold text-amber-200 hover:bg-amber-500/25"
                      title="Kembalikan nilai byte asli sebelum penulisan memori terakhir"
                    >
                      <Undo2 className="h-3 w-3" /> Undo Write
                    </button>
                  )}
                  <button
                    onClick={() => setAutoRefresh((v) => !v)}
                    className={`inline-flex items-center gap-1 rounded border px-2 py-1 text-[11px] ${
                      autoRefresh
                        ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                        : "border-slate-700 bg-slate-800 text-slate-400"
                    }`}
                  >
                    <Activity className="h-3 w-3" /> Auto-Refresh {autoRefresh ? "ON" : "OFF"}
                  </button>
                </div>
              </div>

              {/* Engine Smart Type Preset Strip */}
              {!scanRes && (
                <div className="mt-2 flex flex-wrap items-center gap-1 border-t border-slate-800/80 pt-2 text-[10px]">
                  <span className="mr-1 text-slate-500">Preset Engine:</span>
                  {(
                    [
                      ["i32", "Umum / Wolf / Bakin (Int32)"],
                      ["f32", "Unity / Unreal (Float)"],
                      ["rgss", "XP / VX / Ace (RGSS 2n+1)"],
                      ["xori32", "Unity Obscured (XOR)"],
                      ["f64", "NW.js / Tyrano / GM (Double)"],
                    ] as const
                  ).map(([vt, label]) => (
                    <button
                      key={vt}
                      onClick={() => {
                        setValueType(vt);
                        if (scanMode === "unknowninitial" || scanMode === "exact" || scanMode === "between") {
                          return;
                        }
                        setScanMode("exact");
                      }}
                      className={`rounded border px-2 py-0.5 font-medium transition ${
                        valueType === vt
                          ? "border-cyan-500/50 bg-cyan-500/20 text-cyan-200"
                          : "border-slate-800 bg-[#0d1017] text-slate-400 hover:border-slate-700 hover:text-slate-200"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Split View: Top Scan Results & Bottom Watchlist Freezer */}
            <div className="grid flex-1 grid-rows-2 gap-3 overflow-hidden">
              {/* Scan Results / Pointer Scanner */}
              <div className="flex flex-col overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-[#0e121a] px-3 py-1.5 text-xs">
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => setResultsView("scan")}
                      className={`rounded px-2 py-0.5 font-semibold ${
                        resultsView === "scan"
                          ? "bg-cyan-500/20 text-cyan-300"
                          : "text-slate-400 hover:text-slate-200"
                      }`}
                    >
                      Hasil Scan
                      {scanRes && (
                        <span className="ml-1 font-mono text-[11px]">
                          ({scanRes.totalMatches.toLocaleString()})
                        </span>
                      )}
                    </button>
                    <button
                      onClick={() => setResultsView("pointer")}
                      className={`inline-flex items-center gap-1 rounded px-2 py-0.5 font-semibold ${
                        resultsView === "pointer"
                          ? "bg-violet-500/20 text-violet-300"
                          : "text-slate-400 hover:text-slate-200"
                      }`}
                    >
                      <Crosshair className="h-3 w-3" /> Pointer Scanner
                      {ptrResults.length > 0 && (
                        <span className="font-mono text-[11px]">
                          ({ptrResults.length})
                        </span>
                      )}
                    </button>
                  </div>
                  {resultsView === "scan" &&
                  scanRes &&
                  !scanRes.isUnknownSnapshot &&
                  scanRes.totalMatches > 0 &&
                  scanRes.totalMatches <= 25 ? (
                    <div className="flex flex-wrap items-center gap-1">
                      <input
                        value={batchWriteVal}
                        onChange={(e) => setBatchWriteVal(e.target.value)}
                        className="w-20 rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-0.5 font-mono text-[11px] text-amber-200"
                        placeholder="Nilai..."
                      />
                      <button
                        onClick={() => handleWriteAllMatches()}
                        className="rounded bg-amber-500/20 px-2 py-0.5 text-[10px] font-semibold text-amber-200 hover:bg-amber-500/30"
                        title="Tulis nilai ini ke semua alamat hasil scan (bisa di-Undo 1 klik)"
                      >
                        Write All ({scanRes.totalMatches})
                      </button>
                      {["9999", "999999"].map((preset) => (
                        <button
                          key={preset}
                          onClick={() => {
                            setBatchWriteVal(preset);
                            handleWriteAllMatches(preset);
                          }}
                          className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-300 hover:bg-slate-700"
                        >
                          {preset}
                        </button>
                      ))}
                    </div>
                  ) : resultsView === "scan" ? (
                    <span className="text-[11px] text-slate-500">
                      Klik + Watch atau Ptr (cari alamat permanen)
                    </span>
                  ) : (
                    <span className="text-[11px] text-slate-500">
                      Temukan pointer modul statis agar cheat tetap jalan setelah restart
                    </span>
                  )}
                </div>

                {resultsView === "pointer" ? (
                  <div className="flex flex-1 flex-col overflow-hidden">
                    <div className="flex flex-wrap items-center gap-1.5 border-b border-slate-800 bg-[#101520] px-3 py-2 text-xs">
                      <input
                        value={ptrTargetAddr}
                        onChange={(e) => setPtrTargetAddr(e.target.value)}
                        placeholder="Target Hex (misal: 0x1A2B3C40)"
                        className="min-w-[150px] flex-1 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-[11px] text-violet-200 focus:border-violet-500 focus:outline-none"
                      />
                      <select
                        value={ptrMaxOffset}
                        onChange={(e) => setPtrMaxOffset(Number(e.target.value))}
                        className="rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-1 font-mono text-[11px] text-slate-200"
                        title="Jarak offset maksimum per level"
                      >
                        <option value={0x400}>Max +0x400</option>
                        <option value={0x1000}>Max +0x1000</option>
                        <option value={0x4000}>Max +0x4000</option>
                      </select>
                      <select
                        value={ptrMaxDepth}
                        onChange={(e) => setPtrMaxDepth(Number(e.target.value))}
                        className="rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-1 text-[11px] text-slate-200"
                      >
                        <option value={1}>Depth 1 (Cepat)</option>
                        <option value={2}>Depth 2 (Mendalam)</option>
                      </select>
                      <button
                        onClick={handleScanPointers}
                        disabled={!attached || ptrScanning}
                        className="rounded bg-violet-500 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-violet-400 disabled:opacity-40"
                      >
                        {ptrScanning ? "Scanning..." : "Scan Pointers"}
                      </button>
                      {ptrResults.length > 0 && (
                        <>
                          <button
                            onClick={handleRescanPointers}
                            disabled={!attached || ptrScanning}
                            className="rounded bg-cyan-500/20 px-2 py-1 text-[11px] font-semibold text-cyan-200 hover:bg-cyan-500/30 disabled:opacity-40"
                            title="Saring kandidat pointer menggunakan alamat baru setelah restart game"
                          >
                            Rescan
                          </button>
                          <button
                            onClick={async () => {
                              await api.memClearPointers();
                              setPtrResults([]);
                            }}
                            className="rounded bg-slate-800 px-2 py-1 text-[11px] text-slate-300 hover:bg-slate-700"
                          >
                            Clear
                          </button>
                        </>
                      )}
                    </div>
                    <div className="flex-1 overflow-auto">
                      <table className="w-full text-left text-xs">
                        <thead className="sticky top-0 bg-[#0e121a] text-slate-400">
                          <tr>
                            <th className="px-3 py-1.5">Static Pointer Chain</th>
                            <th className="px-3 py-1.5 w-32">Resolved</th>
                            <th className="px-3 py-1.5 w-28 text-right">Aksi</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-800/60 font-mono">
                          {ptrResults.length === 0 && (
                            <tr>
                              <td
                                colSpan={3}
                                className="px-3 py-6 text-center font-sans text-slate-500"
                              >
                                Klik tombol <strong>Ptr</strong> pada alamat hasil scan atau masukkan hex target lalu klik{" "}
                                <strong>Scan Pointers</strong>.
                              </td>
                            </tr>
                          )}
                          {ptrResults.map((p) => (
                            <tr key={p.displayChain} className="hover:bg-slate-800/30">
                              <td className="px-3 py-1 text-[11px] text-violet-200">
                                {p.displayChain}
                              </td>
                              <td className="px-3 py-1 text-[11px] text-slate-400">
                                {p.resolvedAddress}
                              </td>
                              <td className="px-3 py-1 text-right">
                                <button
                                  onClick={() => handleAddPointerWatch(p)}
                                  className="inline-flex items-center gap-1 rounded bg-violet-500/20 px-2 py-0.5 font-sans text-[10px] font-semibold text-violet-200 hover:bg-violet-500/30"
                                >
                                  <Plus className="h-3 w-3" /> Watch Ptr
                                </button>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </div>
                ) : (
                <div className="flex-1 overflow-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="sticky top-0 bg-[#0e121a] text-slate-400">
                      <tr>
                        <th className="px-3 py-1.5">Address</th>
                        <th className="px-3 py-1.5">Value</th>
                        <th className="px-3 py-1.5 w-40 text-right">Aksi</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-800/60 font-mono">
                      {(!scanRes || scanRes.items.length === 0) && (
                        <tr>
                          <td
                            colSpan={3}
                            className="px-3 py-6 text-center font-sans text-slate-500"
                          >
                            {scanRes?.isUnknownSnapshot ? (
                              <div className="space-y-1 text-cyan-200/90">
                                <div className="font-semibold">
                                  Snapshot Unknown Initial aktif ({scanRes.snapshotMb ?? 0} MB · ~
                                  {scanRes.totalMatches.toLocaleString()} kandidat)
                                </div>
                                <div className="text-[11px] text-slate-400">
                                  Kembali ke game, ubah HP/Stamina/Timer-nya, lalu pilih{" "}
                                  <strong>Decreased / Increased / Changed</strong> dan klik{" "}
                                  <strong>Next Scan</strong>!
                                </div>
                              </div>
                            ) : attached ? (
                              "Masukkan nilai (atau pilih Unknown Initial / String / AoB) lalu klik First Scan."
                            ) : (
                              "Attach ke proses game di panel kiri terlebih dahulu."
                            )}
                          </td>
                        </tr>
                      )}
                      {scanRes?.items.map((item) => {
                        const currNum = Number(item.value);
                        const prevNum = Number(item.previousValue);
                        const hasDelta =
                          item.value !== item.previousValue &&
                          !Number.isNaN(currNum) &&
                          !Number.isNaN(prevNum);
                        const wentUp = hasDelta && currNum > prevNum;
                        const wentDown = hasDelta && currNum < prevNum;
                        return (
                          <tr key={item.address} className="hover:bg-slate-800/30">
                            <td className="px-3 py-1 text-slate-300">{item.address}</td>
                            <td className="px-3 py-1">
                              <span
                                className={
                                  wentUp
                                    ? "text-emerald-300"
                                    : wentDown
                                    ? "text-rose-300"
                                    : "text-cyan-300"
                                }
                              >
                                {item.value}
                              </span>
                              {wentUp && (
                                <span className="ml-1.5 text-[10px] text-emerald-400">
                                  ▲ ({item.previousValue})
                                </span>
                              )}
                              {wentDown && (
                                <span className="ml-1.5 text-[10px] text-rose-400">
                                  ▼ ({item.previousValue})
                                </span>
                              )}
                            </td>
                            <td className="px-3 py-1 text-right">
                              <div className="inline-flex items-center gap-1">
                                <button
                                  onClick={() => {
                                    setPtrTargetAddr(item.address);
                                    setResultsView("pointer");
                                  }}
                                  className="inline-flex items-center gap-0.5 rounded bg-violet-500/15 px-1.5 py-0.5 font-sans text-[10px] text-violet-300 hover:bg-violet-500/25"
                                  title="Cari static pointer permanen untuk alamat ini"
                                >
                                  <Crosshair className="h-2.5 w-2.5" /> Ptr
                                </button>
                                <button
                                  onClick={() => handleAddWatch(item.address, item.value)}
                                  className="inline-flex items-center gap-1 rounded bg-cyan-500/15 px-2 py-0.5 font-sans text-[11px] text-cyan-300 hover:bg-cyan-500/25"
                                >
                                  <Plus className="h-3 w-3" /> Watch
                                </button>
                              </div>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
                )}
              </div>

              {/* Watchlist & Value Freezer */}
              <div className="flex flex-col overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
                <div className="flex items-center justify-between border-b border-slate-800 bg-[#0e121a] px-3 py-1.5 text-xs">
                  <span className="font-semibold text-amber-300">
                    Active Watchlist &amp; Value Freezer ({watchlist.length})
                  </span>
                  <div className="flex items-center gap-2">
                    <span className="hidden text-[11px] text-slate-500 sm:inline">
                      Nilai Freeze dikunci tiap 160ms
                    </span>
                    <button
                      onClick={() => setShowManualAdd((v) => !v)}
                      className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[10px] font-medium text-cyan-300 hover:bg-slate-700"
                    >
                      <Plus className="h-3 w-3" /> Alamat Manual
                    </button>
                  </div>
                </div>
                {showManualAdd && (
                  <div className="flex flex-wrap items-center gap-1.5 border-b border-slate-800 bg-[#101520] px-3 py-2 text-xs">
                    <input
                      value={manualLabel}
                      onChange={(e) => setManualLabel(e.target.value)}
                      placeholder="Label (misal: Gold)"
                      className="w-28 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 text-[11px] text-slate-200"
                    />
                    <input
                      value={manualAddr}
                      onChange={(e) => setManualAddr(e.target.value)}
                      placeholder="Hex Address (0x...)"
                      className="min-w-[140px] flex-1 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-[11px] text-cyan-200"
                    />
                    <input
                      value={manualVal}
                      onChange={(e) => setManualVal(e.target.value)}
                      placeholder="Nilai"
                      className="w-20 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-[11px] text-slate-200"
                    />
                    <button
                      onClick={handleAddManualWatch}
                      className="rounded bg-cyan-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 hover:bg-cyan-400"
                    >
                      Tambah
                    </button>
                  </div>
                )}
                <div className="flex-1 overflow-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="sticky top-0 bg-[#0e121a] text-slate-400">
                      <tr>
                        <th className="px-3 py-1.5 w-16">Freeze</th>
                        <th className="px-3 py-1.5">Label</th>
                        <th className="px-3 py-1.5 w-32">Address</th>
                        <th className="px-3 py-1.5 w-24">Live</th>
                        <th className="px-3 py-1.5 w-36">Set / Freeze Val</th>
                        <th className="px-3 py-1.5 w-12"></th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-800/60">
                      {watchlist.length === 0 && (
                        <tr>
                          <td colSpan={6} className="px-3 py-6 text-center text-slate-500">
                            Watchlist kosong. Tambahkan alamat dari hasil scan atau muat Cheat Table.
                          </td>
                        </tr>
                      )}
                      {watchlist.map((w) => (
                        <tr
                          key={w.id}
                          className={
                            w.frozen ? "bg-amber-950/20" : "hover:bg-slate-800/30"
                          }
                        >
                          <td className="px-3 py-1.5">
                            <button
                              onClick={() => handleToggleFreeze(w)}
                              className={`inline-flex items-center gap-1 rounded px-2 py-0.5 text-[10px] font-semibold ${
                                w.frozen
                                  ? "bg-amber-500/25 text-amber-200 border border-amber-500/40"
                                  : "bg-slate-800 text-slate-400 border border-slate-700"
                              }`}
                            >
                              {w.frozen ? (
                                <Lock className="h-3 w-3" />
                              ) : (
                                <Unlock className="h-3 w-3" />
                              )}
                            </button>
                          </td>
                          <td className="px-3 py-1.5">
                            <input
                              value={
                                editingWatchLabel?.id === w.id
                                  ? editingWatchLabel.value
                                  : w.label
                              }
                              onFocus={() =>
                                setEditingWatchLabel({ id: w.id, value: w.label })
                              }
                              onChange={(e) =>
                                setEditingWatchLabel({
                                  id: w.id,
                                  value: e.target.value,
                                })
                              }
                              onBlur={async () => {
                                if (editingWatchLabel?.id === w.id) {
                                  const nextLabel = editingWatchLabel.value;
                                  setEditingWatchLabel(null);
                                  if (nextLabel !== w.label) {
                                    const updated = await api.memUpdateWatch({
                                      id: w.id,
                                      label: nextLabel,
                                    });
                                    setWatchlist(updated);
                                  }
                                }
                              }}
                              onKeyDown={(e) => {
                                if (e.key === "Enter") {
                                  (e.target as HTMLInputElement).blur();
                                }
                              }}
                              className="w-full rounded border border-transparent bg-transparent px-1 py-0.5 text-xs text-slate-200 hover:border-slate-700 focus:border-cyan-500 focus:bg-[#0b0d12] focus:outline-none"
                            />
                          </td>
                          <td className="px-3 py-1.5 font-mono text-[11px] text-slate-400">
                            <div className="flex items-center gap-1">
                              {w.pointerModule && (
                                <span
                                  className="rounded bg-violet-500/20 px-1 py-0.5 text-[9px] font-bold text-violet-300"
                                  title={`${w.pointerModule}+0x${(
                                    w.pointerBaseOffset ?? 0
                                  ).toString(16).toUpperCase()} → [${(
                                    w.pointerOffsets ?? []
                                  )
                                    .map((o) => `+0x${o.toString(16).toUpperCase()}`)
                                    .join(", ")}]`}
                                >
                                  PTR
                                </span>
                              )}
                              <span>{w.address}</span>
                            </div>
                          </td>
                          <td className="px-3 py-1.5 font-mono text-xs text-emerald-300">
                            {w.currentValue}
                          </td>
                          <td className="px-3 py-1.5">
                            <div className="flex gap-1">
                              <input
                                value={
                                  editingWatchVal?.id === w.id
                                    ? editingWatchVal.value
                                    : w.freezeValue
                                }
                                onFocus={() =>
                                  setEditingWatchVal({
                                    id: w.id,
                                    value: w.freezeValue,
                                  })
                                }
                                onChange={(e) =>
                                  setEditingWatchVal({
                                    id: w.id,
                                    value: e.target.value,
                                  })
                                }
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    const val =
                                      editingWatchVal?.id === w.id
                                        ? editingWatchVal.value
                                        : w.freezeValue;
                                    setEditingWatchVal(null);
                                    handleWriteWatch(w, val);
                                  }
                                }}
                                onBlur={() => {
                                  if (editingWatchVal?.id === w.id) {
                                    const val = editingWatchVal.value;
                                    setEditingWatchVal(null);
                                    if (val !== w.freezeValue) {
                                      setWatchlist((prev) =>
                                        prev.map((x) =>
                                          x.id === w.id
                                            ? { ...x, freezeValue: val }
                                            : x
                                        )
                                      );
                                    }
                                  }
                                }}
                                className="w-20 rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-0.5 font-mono text-xs text-cyan-200"
                              />
                              <button
                                onMouseDown={(e) => {
                                  e.preventDefault();
                                  const val =
                                    editingWatchVal?.id === w.id
                                      ? editingWatchVal.value
                                      : w.freezeValue;
                                  setEditingWatchVal(null);
                                  handleWriteWatch(w, val);
                                }}
                                className="rounded bg-cyan-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/30"
                              >
                                Set
                              </button>
                            </div>
                          </td>
                          <td className="px-3 py-1.5 text-right">
                            <button
                              onClick={async () => {
                                const updated = await api.memRemoveWatch(w.id);
                                setWatchlist(updated);
                              }}
                              className="text-slate-500 hover:text-rose-400"
                            >
                              <Trash2 className="h-3.5 w-3.5" />
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          </div>
        </div>
  );
}
