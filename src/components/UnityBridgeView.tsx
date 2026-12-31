import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Download,
  Gauge,
  Lock,
  Play,
  RefreshCw,
  Search,
  Sparkles,
  Trash2,
  Unlock,
  Wifi,
  WifiOff,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  GameRecord,
  UnityBridgeInstallStatus,
  UnityBridgeStatus,
} from "../types";

interface Props {
  games: GameRecord[];
  selectedGame: GameRecord | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function UnityBridgeView({ games, selectedGame, onNotify }: Props) {
  const unityGames = useMemo(
    () => games.filter((g) => g.engine.toLowerCase().includes("unity")),
    [games]
  );

  const [selectedId, setSelectedId] = useState<string>(
    selectedGame && selectedGame.engine.toLowerCase().includes("unity")
      ? selectedGame.id
      : unityGames[0]?.id ?? ""
  );
  const activeGame =
    unityGames.find((g) => g.id === selectedId) ?? unityGames[0] ?? null;

  const [installStatus, setInstallStatus] =
    useState<UnityBridgeInstallStatus | null>(null);
  const [bridgeStatus, setBridgeStatus] = useState<UnityBridgeStatus | null>(
    null
  );
  const [busyMsg, setBusyMsg] = useState<string | null>(null);
  const [scanQuery, setScanQuery] = useState("");
  const [catFilter, setCatFilter] = useState<"ALL" | "Currency" | "Stats" | "Match">(
    "ALL"
  );
  const [editValues, setEditValues] = useState<Record<string, string>>({});

  useEffect(() => {
    if (selectedGame && selectedGame.engine.toLowerCase().includes("unity")) {
      setSelectedId(selectedGame.id);
    } else if (!selectedId && unityGames[0]) {
      setSelectedId(unityGames[0].id);
    }
  }, [selectedGame, unityGames, selectedId]);

  const checkInstall = async (dir: string) => {
    try {
      const st = await api.unityBridgeCheckInstall(dir);
      setInstallStatus(st);
    } catch {
      setInstallStatus(null);
    }
  };

  useEffect(() => {
    if (activeGame) {
      checkInstall(activeGame.installDir);
    } else {
      setInstallStatus(null);
    }
  }, [activeGame]);

  // Poll Unity Bridge status every 1.1s while this tab is open
  useEffect(() => {
    let alive = true;
    const poll = async () => {
      try {
        const st = await api.unityBridgeStatus();
        if (alive) setBridgeStatus(st);
      } catch {
        // ignore
      }
    };
    poll();
    const timer = window.setInterval(poll, 1100);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const handleInstallBepInEx = async () => {
    if (!activeGame) return;
    setBusyMsg("Mengunduh & memasang BepInEx resmi...");
    try {
      await api.unityBepinexInstall(activeGame.installDir);
      const st = await api.unityBridgeInstall(activeGame.installDir);
      setInstallStatus(st);
      onNotify(
        `BepInEx + Unity Live Bridge (${st.backend}) berhasil dipasang!`,
        "ok"
      );
    } catch (e) {
      onNotify(`Gagal pasang BepInEx/Bridge: ${e}`, "err");
    } finally {
      setBusyMsg(null);
    }
  };

  const handleInstallBridge = async (launchAfter: boolean) => {
    if (!activeGame) return;
    setBusyMsg(
      launchAfter
        ? "Memasang Unity Live Bridge & menjalankan game..."
        : "Memasang Unity Live Bridge..."
    );
    try {
      const st = await api.unityBridgeInstall(activeGame.installDir);
      setInstallStatus(st);
      if (launchAfter && activeGame.exePath) {
        const res = await api.launchGameSmart(activeGame.id, true);
        onNotify(res.message, "ok");
      } else {
        onNotify(
          `Unity Live Bridge (${st.backend}) terpasang di BepInEx/plugins!`,
          "ok"
        );
      }
    } catch (e) {
      onNotify(String(e), "err");
    } finally {
      setBusyMsg(null);
    }
  };

  const handleUninstallBridge = async () => {
    if (!activeGame) return;
    try {
      const st = await api.unityBridgeUninstall(activeGame.installDir);
      setInstallStatus(st);
      onNotify("RINIGToolUnityBridge.dll dihapus dari game.", "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const sendCmd = async (
    action: string,
    opts?: {
      targetId?: string;
      value?: string;
      query?: string;
      floatVal?: number;
      toast?: string;
    }
  ) => {
    try {
      await api.unityBridgeCommand({
        action,
        targetId: opts?.targetId ?? null,
        value: opts?.value ?? null,
        query: opts?.query ?? null,
        floatVal: opts?.floatVal ?? null,
      });
      if (opts?.toast) onNotify(opts.toast, "ok");
    } catch (e) {
      onNotify(`Perintah Unity Bridge gagal: ${e}`, "err");
    }
  };

  const fields = bridgeStatus?.fields ?? [];
  const filteredFields = useMemo(
    () =>
      catFilter === "ALL"
        ? fields
        : fields.filter((f) => f.category === catFilter),
    [fields, catFilter]
  );

  const connected = bridgeStatus?.connected ?? false;
  const curSpeed = bridgeStatus?.timeScale ?? 1.0;

  return (
    <div className="flex flex-1 flex-col gap-3 overflow-auto pr-1">
      {/* Top Bar: Unity Game Selector + BepInEx / Bridge Installer + Status */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-lg border border-slate-800 bg-[#121620] p-3">
        <div className="flex flex-wrap items-center gap-2">
          <select
            value={activeGame?.id ?? ""}
            onChange={(e) => setSelectedId(e.target.value)}
            className="max-w-xs rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 text-xs text-slate-200"
          >
            {unityGames.length === 0 && (
              <option value="">
                Belum ada game Unity di Library (Drag &amp; Drop Game.exe!)
              </option>
            )}
            {unityGames.map((g) => (
              <option key={g.id} value={g.id}>
                {g.name} ({g.engine})
              </option>
            ))}
          </select>

          {activeGame && installStatus && !installStatus.bepinexInstalled && (
            <button
              onClick={handleInstallBepInEx}
              disabled={!!busyMsg}
              className="inline-flex items-center gap-1.5 rounded-md bg-violet-500 px-3 py-1.5 text-xs font-semibold text-white hover:bg-violet-400 disabled:opacity-50"
            >
              <Download className="h-3.5 w-3.5" />
              {busyMsg ?? "Pasang BepInEx + Bridge (1-Klik)"}
            </button>
          )}

          {activeGame && installStatus?.bepinexInstalled && (
            <>
              <button
                onClick={() => handleInstallBridge(true)}
                disabled={!!busyMsg}
                className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-50"
              >
                <Play className="h-3.5 w-3.5" />
                {installStatus.bridgeInstalled
                  ? "Main + Live Bridge"
                  : "Pasang Bridge & Main"}
              </button>
              {!installStatus.bridgeInstalled ? (
                <button
                  onClick={() => handleInstallBridge(false)}
                  disabled={!!busyMsg}
                  className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
                >
                  <Box className="h-3.5 w-3.5" /> Pasang DLL Saja
                </button>
              ) : (
                <button
                  onClick={handleUninstallBridge}
                  className="inline-flex items-center gap-1 rounded-md border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-xs text-rose-300 hover:bg-rose-500/20"
                  title="Hapus RINIGToolUnityBridge.dll dari folder BepInEx/plugins"
                >
                  <Trash2 className="h-3.5 w-3.5" /> Hapus Bridge
                </button>
              )}
            </>
          )}
        </div>

        <div className="flex items-center gap-2 text-xs">
          {connected ? (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/40 bg-emerald-500/15 px-3 py-1 text-emerald-300">
              <Wifi className="h-3.5 w-3.5" />
              {bridgeStatus?.gameName || "Unity"} ({bridgeStatus?.backend}) ·{" "}
              Scene: {bridgeStatus?.sceneName || "-"}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-slate-700 bg-slate-800/60 px-3 py-1 text-slate-400">
              <WifiOff className="h-3.5 w-3.5" />
              Menunggu Unity di port {bridgeStatus?.port ?? 41938}
            </span>
          )}
        </div>
      </div>

      {busyMsg && (
        <div className="rounded-lg border border-cyan-500/30 bg-cyan-950/25 px-3 py-2 text-xs text-cyan-200">
          {busyMsg}
        </div>
      )}

      {/* Row 2: Universal Unity Speedhack (Time.timeScale) + Auto-Finder Controls */}
      <div className="grid grid-cols-1 gap-3 lg:grid-cols-12">
        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3 lg:col-span-5">
          <div className="flex items-center justify-between">
            <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-300">
              <Gauge className="h-3.5 w-3.5 text-amber-400" />
              Universal Speedhack (Time.timeScale)
            </h3>
            <span className="font-mono text-xs text-amber-300">
              {curSpeed.toFixed(2)}x
            </span>
          </div>
          <p className="mt-0.5 text-[11px] text-slate-500">
            Bekerja otomatis di 100% game Unity Mono &amp; IL2CPP tanpa scan memori.
          </p>
          <div className="mt-2.5 flex flex-wrap gap-1.5">
            {[0, 0.25, 0.5, 1, 2, 3, 5].map((sp) => {
              const active = Math.abs(curSpeed - sp) < 0.05;
              return (
                <button
                  key={sp}
                  disabled={!connected}
                  onClick={() =>
                    sendCmd("set_timescale", {
                      floatVal: sp,
                      toast: `Unity Time.timeScale diset ke ${sp}x`,
                    })
                  }
                  className={`rounded-md border px-2.5 py-1 font-mono text-xs font-semibold transition disabled:opacity-40 ${
                    active
                      ? "border-amber-400/60 bg-amber-400/20 text-amber-200"
                      : "border-slate-700 bg-[#0b0d12] text-slate-300 hover:border-slate-600"
                  }`}
                >
                  {sp === 0 ? "Pause 0x" : `${sp}x`}
                </button>
              );
            })}
          </div>
        </div>

        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3 lg:col-span-7">
          <div className="flex items-center justify-between">
            <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-300">
              <Sparkles className="h-3.5 w-3.5 text-cyan-400" />
              Live Auto-Finder Gold / HP / Stats (Tanpa UMS!)
            </h3>
            {bridgeStatus?.lastActionMsg && (
              <span className="max-w-xs truncate font-mono text-[10px] text-emerald-300/90">
                {bridgeStatus.lastActionMsg}
              </span>
            )}
          </div>
          <p className="mt-0.5 text-[11px] text-slate-500">
            Memindai langsung field C# / IL2CPP aktif (<code>gold</code>, <code>money</code>, <code>hp</code>, <code>exp</code>, <code>level</code>, <code>所持金</code>, dll.) atau ketik nama kustom.
          </p>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            <div className="relative min-w-[180px] flex-1">
              <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
              <input
                value={scanQuery}
                onChange={(e) => setScanQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && connected) {
                    sendCmd("scan_fields", { query: scanQuery.trim() });
                  }
                }}
                placeholder="Kosong = Auto Gold/Stats, atau ketik filter (misal: coin, atk)..."
                className="w-full rounded-md border border-slate-700 bg-[#0b0d12] py-1.5 pl-8 pr-3 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
              />
            </div>
            <button
              disabled={!connected}
              onClick={() =>
                sendCmd("scan_fields", {
                  query: scanQuery.trim(),
                  toast: "Memindai field Unity aktif...",
                })
              }
              className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
            >
              <Zap className="h-3.5 w-3.5" /> Auto-Scan Live
            </button>
            <button
              disabled={!connected || fields.length === 0}
              onClick={() => sendCmd("refresh_fields")}
              className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700 disabled:opacity-40"
              title="Baca ulang nilai terbaru dari game"
            >
              <RefreshCw className="h-3.5 w-3.5" /> Refresh
            </button>
          </div>
        </div>
      </div>

      {/* Live Discovered Unity Fields Table */}
      <div className="flex flex-1 flex-col overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-[#0e121a] px-3 py-2 text-xs">
          <div className="font-semibold text-slate-200">
            Field Live Terdeteksi ({filteredFields.length})
          </div>
          <div className="flex items-center gap-1 text-[10px]">
            {(["ALL", "Currency", "Stats", "Match"] as const).map((c) => (
              <button
                key={c}
                onClick={() => setCatFilter(c)}
                className={`rounded border px-2 py-0.5 font-medium ${
                  catFilter === c
                    ? "border-cyan-500/50 bg-cyan-500/20 text-cyan-200"
                    : "border-slate-800 bg-[#0b0d12] text-slate-400 hover:text-slate-200"
                }`}
              >
                {c === "ALL" ? "Semua" : c}
              </button>
            ))}
          </div>
        </div>

        <div className="flex-1 overflow-auto">
          {filteredFields.length === 0 ? (
            <div className="flex h-48 flex-col items-center justify-center px-6 text-center text-xs text-slate-500">
              {connected ? (
                <>
                  <p className="text-slate-300">
                    Game Unity sudah terhubung! Klik{" "}
                    <strong className="text-cyan-300">Auto-Scan Live</strong> saat
                    berada di dalam gameplay untuk menemukan Gold, HP, EXP, &amp; Stats otomatis.
                  </p>
                </>
              ) : (
                <>
                  <p className="text-slate-300">
                    Pilih game Unity di atas → pasang <strong>BepInEx + Unity Live Bridge</strong> → klik <strong>Main + Live Bridge</strong>.
                  </p>
                  <p className="mt-1 text-[11px] text-slate-500">
                    Mendukung otomatis <strong>Unity Mono (BepInEx 5)</strong> dan{" "}
                    <strong>Unity IL2CPP (BepInEx 6)</strong>. Jika game IL2CPP baru pertama kali memasang BepInEx, tunggu 10–20 detik saat peluncuran pertama untuk generate interop.
                  </p>
                </>
              )}
            </div>
          ) : (
            <table className="w-full text-left text-xs">
              <thead className="sticky top-0 bg-[#0f131c] text-[10px] uppercase text-slate-500">
                <tr>
                  <th className="px-3 py-1.5">Kategori</th>
                  <th className="px-3 py-1.5">Class · Field</th>
                  <th className="px-3 py-1.5">Objek / Scope</th>
                  <th className="px-3 py-1.5">Tipe</th>
                  <th className="px-3 py-1.5">Nilai Live</th>
                  <th className="px-3 py-1.5 text-right">Edit Cepat</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/70">
                {filteredFields.map((f) => {
                  const draft = editValues[f.id] ?? f.value;
                  const isNumeric = f.fieldType !== "bool";
                  return (
                    <tr key={f.id} className="hover:bg-slate-800/30">
                      <td className="px-3 py-1.5">
                        <span
                          className={`rounded px-1.5 py-0.5 font-mono text-[10px] ${
                            f.category === "Currency"
                              ? "bg-amber-500/20 text-amber-300"
                              : f.category === "Stats"
                                ? "bg-emerald-500/20 text-emerald-300"
                                : "bg-slate-700/50 text-slate-300"
                          }`}
                        >
                          {f.category}
                        </span>
                      </td>
                      <td className="px-3 py-1.5 font-mono">
                        <span className="text-slate-400">{f.className}.</span>
                        <span className="font-semibold text-slate-100">
                          {f.fieldName}
                        </span>
                      </td>
                      <td className="max-w-[140px] truncate px-3 py-1.5 text-[11px] text-slate-400">
                        {f.isStatic ? "Static" : f.objectName}
                      </td>
                      <td className="px-3 py-1.5 font-mono text-[10px] text-slate-400">
                        {f.fieldType}
                      </td>
                      <td className="px-3 py-1.5 font-mono font-semibold text-cyan-300">
                        {f.value}
                      </td>
                      <td className="px-3 py-1.5">
                        <div className="flex items-center justify-end gap-1">
                          {isNumeric ? (
                            <>
                              <input
                                value={draft}
                                onChange={(e) =>
                                  setEditValues((prev) => ({
                                    ...prev,
                                    [f.id]: e.target.value,
                                  }))
                                }
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    sendCmd("set_field", {
                                      targetId: f.id,
                                      value: draft,
                                    });
                                  }
                                }}
                                className="w-24 rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-0.5 font-mono text-xs text-cyan-200"
                              />
                              <button
                                onClick={() =>
                                  sendCmd("set_field", {
                                    targetId: f.id,
                                    value: draft,
                                  })
                                }
                                className="rounded bg-cyan-500/20 px-2 py-0.5 text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/30"
                              >
                                Set
                              </button>
                              <button
                                onClick={() => {
                                  const next = String((Number(f.value) || 0) + 10000);
                                  setEditValues((prev) => ({
                                    ...prev,
                                    [f.id]: next,
                                  }));
                                  sendCmd("set_field", {
                                    targetId: f.id,
                                    value: next,
                                  });
                                }}
                                className="rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-300 hover:bg-amber-500/25"
                                title="Tambah +10,000"
                              >
                                +10k
                              </button>
                            </>
                          ) : (
                            <button
                              onClick={() =>
                                sendCmd("set_field", {
                                  targetId: f.id,
                                  value: f.value === "true" ? "false" : "true",
                                })
                              }
                              className="rounded bg-violet-500/20 px-2 py-0.5 font-mono text-[10px] text-violet-200 hover:bg-violet-500/30"
                            >
                              Toggle
                            </button>
                          )}
                          <button
                            onClick={() =>
                              sendCmd(
                                f.frozen ? "unfreeze_field" : "freeze_field",
                                {
                                  targetId: f.id,
                                  value: draft,
                                }
                              )
                            }
                            className={`rounded p-1 ${
                              f.frozen
                                ? "bg-emerald-500/20 text-emerald-300"
                                : "text-slate-500 hover:bg-slate-800 hover:text-slate-200"
                            }`}
                            title={f.frozen ? "Lepas Freeze" : "Kunci nilai (Freeze)"}
                          >
                            {f.frozen ? (
                              <Lock className="h-3.5 w-3.5" />
                            ) : (
                              <Unlock className="h-3.5 w-3.5" />
                            )}
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
