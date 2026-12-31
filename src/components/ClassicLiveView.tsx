import { useEffect, useMemo, useState } from "react";
import {
  Crosshair,
  Database,
  FileSearch,
  RefreshCw,
  Search,
  Sparkles,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  AutoLocateResponse,
  GameRecord,
  ProcessInfo,
  RgssProcessInfo,
  WolfBasicDataReport,
} from "../types";

interface Props {
  games: GameRecord[];
  selectedGame: GameRecord | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function ClassicLiveView({ games, selectedGame, onNotify }: Props) {
  const [engineTab, setEngineTab] = useState<"wolf" | "rgss">(() => {
    const e = selectedGame?.engine.toLowerCase() ?? "";
    if (e.includes("vx") || e.includes("maker xp")) return "rgss";
    return "wolf";
  });

  // Shared process picker
  const [processes, setProcesses] = useState<ProcessInfo[]>([]);
  const [selectedPid, setSelectedPid] = useState<number>(0);

  // Wolf RPG State
  const wolfGames = useMemo(
    () => games.filter((g) => g.engine.toLowerCase().includes("wolf")),
    [games]
  );
  const [wolfGameId, setWolfGameId] = useState<string>(wolfGames[0]?.id ?? "");
  const activeWolfGame =
    wolfGames.find((g) => g.id === wolfGameId) ?? wolfGames[0] ?? null;
  const [basicData, setBasicData] = useState<WolfBasicDataReport | null>(null);
  const [bdSearch, setBdSearch] = useState("");
  const [bdOnlyHighlight, setBdOnlyHighlight] = useState(true);
  const [wolfPrimary, setWolfPrimary] = useState("");
  const [wolfSecondary, setWolfSecondary] = useState("");
  const [wolfDist, setWolfDist] = useState(1024);

  // RGSS State
  const [rgssInfo, setRgssInfo] = useState<RgssProcessInfo | null>(null);
  const [rgssGold, setRgssGold] = useState("");
  const [rgssSecondary, setRgssSecondary] = useState("");
  const [rgssSavePath, setRgssSavePath] = useState<string | null>(null);
  const [rgssDist, setRgssDist] = useState(256);

  // Shared live locate results
  const [locating, setLocating] = useState(false);
  const [locateRes, setLocateRes] = useState<AutoLocateResponse | null>(null);
  const [writeDrafts, setWriteDrafts] = useState<Record<string, string>>({});

  const loadProcesses = async () => {
    try {
      const list = await api.memListProcesses();
      setProcesses(list);
      if (!selectedPid) {
        const preferred = list.find((p) => {
          const n = p.name.toLowerCase();
          return n === "gamepro.exe" || n === "game.exe";
        });
        if (preferred) setSelectedPid(preferred.pid);
      }
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    loadProcesses();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!wolfGameId && wolfGames[0]) setWolfGameId(wolfGames[0].id);
  }, [wolfGames, wolfGameId]);

  const handleLoadBasicData = async () => {
    if (!activeWolfGame) return;
    try {
      const rep = await api.wolfInspectBasicdata(activeWolfGame.installDir);
      setBasicData(rep);
      onNotify(
        `BasicData terbaca (${rep.totalEntries} label, ${rep.highlightedCount} Currency/Stats).`,
        "ok"
      );
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleInspectRgssProc = async (pid: number) => {
    if (!pid) return;
    try {
      const info = await api.rgssInspectProcess(pid);
      setRgssInfo(info);
      onNotify(
        info.detected
          ? `Terdeteksi ${info.rgssVersion} (${info.dllName} @ ${info.baseAddress})`
          : "Proses ini tidak memuat RGSS*.dll (XP/VX/Ace).",
        info.detected ? "ok" : "err"
      );
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleWolfLocate = async () => {
    if (!selectedPid) {
      onNotify("Pilih proses game Wolf RPG (GamePro.exe / Game.exe) dulu.", "err");
      return;
    }
    const p = parseInt(wolfPrimary.trim(), 10);
    if (Number.isNaN(p)) {
      onNotify("Masukkan angka utama (misal Gold saat ini).", "err");
      return;
    }
    const sRaw = wolfSecondary.trim();
    const s = sRaw ? parseInt(sRaw, 10) : null;
    setLocating(true);
    try {
      const res = await api.wolfAutoLocateLive({
        pid: selectedPid,
        primaryVal: p,
        secondaryVal: s !== null && !Number.isNaN(s) ? s : null,
        maxDistance: wolfDist,
      });
      setLocateRes(res);
      onNotify(res.summary, res.matches.length > 0 ? "ok" : "err");
    } catch (e) {
      onNotify(String(e), "err");
    } finally {
      setLocating(false);
    }
  };

  const handleRgssLocate = async () => {
    if (!selectedPid) {
      onNotify("Pilih proses Game.exe RPG Maker XP/VX/Ace dulu.", "err");
      return;
    }
    const gRaw = rgssGold.trim();
    const g = gRaw ? parseInt(gRaw, 10) : null;
    const sRaw = rgssSecondary.trim();
    const s = sRaw ? parseInt(sRaw, 10) : null;
    setLocating(true);
    try {
      const res = await api.rgssAutoLocateLive({
        pid: selectedPid,
        gold: g !== null && !Number.isNaN(g) ? g : null,
        secondaryVal: s !== null && !Number.isNaN(s) ? s : null,
        savePath: rgssSavePath,
        maxDistance: rgssDist,
      });
      setLocateRes(res);
      onNotify(res.summary, res.matches.length > 0 ? "ok" : "err");
    } catch (e) {
      onNotify(String(e), "err");
    } finally {
      setLocating(false);
    }
  };

  const handleLiveWrite = async (
    address: string,
    valStr: string,
    encoding: "rgss" | "i32"
  ) => {
    if (!selectedPid) return;
    const n = parseInt(valStr.trim(), 10);
    if (Number.isNaN(n)) {
      onNotify("Masukkan angka bulat yang valid.", "err");
      return;
    }
    try {
      await api.classicLiveWrite(selectedPid, address, n, encoding);
      setLocateRes((prev) =>
        prev
          ? {
              ...prev,
              matches: prev.matches.map((m) =>
                m.address === address ? { ...m, currentValue: n } : m
              ),
            }
          : prev
      );
      onNotify(`Alamat ${address} diubah ke ${n} (${encoding})!`, "ok");
    } catch (e) {
      onNotify(`Gagal menulis memori: ${e}`, "err");
    }
  };

  const filteredBdEntries = useMemo(() => {
    if (!basicData) return [];
    const q = bdSearch.trim().toLowerCase();
    return basicData.entries.filter((e) => {
      if (bdOnlyHighlight && e.category === "Other") return false;
      if (!q) return true;
      return (
        e.fieldName.toLowerCase().includes(q) ||
        e.source.toLowerCase().includes(q) ||
        e.typeName.toLowerCase().includes(q)
      );
    });
  }, [basicData, bdSearch, bdOnlyHighlight]);

  return (
    <div className="flex flex-1 flex-col gap-3 overflow-auto pr-1">
      {/* Mode Switch + Target Process Picker */}
      <div className="flex flex-wrap items-center justify-between gap-2.5 rounded-lg border border-slate-800 bg-[#121620] p-3">
        <div className="flex rounded-md border border-slate-800 bg-[#0b0d12] p-1 text-xs">
          <button
            onClick={() => {
              setEngineTab("wolf");
              setLocateRes(null);
            }}
            className={`rounded px-3 py-1 font-medium ${
              engineTab === "wolf"
                ? "bg-amber-500/20 text-amber-200"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            Wolf RPG Editor (Live &amp; BasicData)
          </button>
          <button
            onClick={() => {
              setEngineTab("rgss");
              setLocateRes(null);
            }}
            className={`rounded px-3 py-1 font-medium ${
              engineTab === "rgss"
                ? "bg-cyan-500/20 text-cyan-200"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            RPG Maker XP / VX / VX Ace (RGSS)
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2 text-xs">
          <select
            value={selectedPid}
            onChange={(e) => {
              const pid = Number(e.target.value);
              setSelectedPid(pid);
              setRgssInfo(null);
            }}
            className="max-w-xs rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-xs text-slate-200"
          >
            <option value={0}>-- Pilih Proses Game Berjalan --</option>
            {processes.map((p) => (
              <option key={p.pid} value={p.pid}>
                {p.name} (PID {p.pid} · {p.memoryMb.toFixed(0)} MB)
              </option>
            ))}
          </select>
          <button
            onClick={loadProcesses}
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Refresh
          </button>
          {engineTab === "rgss" && selectedPid > 0 && (
            <button
              onClick={() => handleInspectRgssProc(selectedPid)}
              className="inline-flex items-center gap-1 rounded bg-cyan-500/20 px-2.5 py-1.5 text-xs font-medium text-cyan-200 hover:bg-cyan-500/30"
            >
              <Crosshair className="h-3.5 w-3.5" /> Cek RGSS DLL
            </button>
          )}
        </div>
      </div>

      {/* WOLF RPG MODE */}
      {engineTab === "wolf" && (
        <div className="grid grid-cols-1 gap-3 lg:grid-cols-12">
          {/* Left: BasicData Variable & Database Map */}
          <div className="flex flex-col rounded-lg border border-slate-800 bg-[#121620] p-3 lg:col-span-6">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-amber-200">
                <Database className="h-3.5 w-3.5" />
                Wolf BasicData Map (CDataBase / SysDatabase)
              </h3>
              <div className="flex items-center gap-1.5">
                <select
                  value={activeWolfGame?.id ?? ""}
                  onChange={(e) => setWolfGameId(e.target.value)}
                  className="max-w-[160px] rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 text-[11px] text-slate-200"
                >
                  {wolfGames.length === 0 && (
                    <option value="">Belum ada game Wolf RPG</option>
                  )}
                  {wolfGames.map((g) => (
                    <option key={g.id} value={g.id}>
                      {g.name}
                    </option>
                  ))}
                </select>
                <button
                  disabled={!activeWolfGame}
                  onClick={handleLoadBasicData}
                  className="rounded bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 hover:bg-amber-400 disabled:opacity-40"
                >
                  Baca BasicData
                </button>
              </div>
            </div>

            {basicData && (
              <>
                <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
                  <div className="relative flex-1">
                    <Search className="absolute left-2 top-1.5 h-3.5 w-3.5 text-slate-500" />
                    <input
                      value={bdSearch}
                      onChange={(e) => setBdSearch(e.target.value)}
                      placeholder="Cari label (Gold, HP, 所持金, ATK)..."
                      className="w-full rounded border border-slate-700 bg-[#0b0d12] py-1 pl-7 pr-2 text-xs text-slate-200"
                    />
                  </div>
                  <label className="flex cursor-pointer items-center gap-1.5 text-[11px] text-slate-300">
                    <input
                      type="checkbox"
                      checked={bdOnlyHighlight}
                      onChange={(e) => setBdOnlyHighlight(e.target.checked)}
                      className="accent-amber-500"
                    />
                    Hanya Currency/Stats ({basicData.highlightedCount})
                  </label>
                </div>

                <div className="mt-2 max-h-56 overflow-auto rounded border border-slate-800 bg-[#0b0e15]">
                  <table className="w-full text-left text-xs">
                    <thead className="sticky top-0 bg-[#0f131c] text-[10px] uppercase text-slate-500">
                      <tr>
                        <th className="px-2 py-1">Kategori</th>
                        <th className="px-2 py-1">Sumber</th>
                        <th className="px-2 py-1">Nama Variabel / Field</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-slate-800/60">
                      {filteredBdEntries.slice(0, 150).map((e, idx) => (
                        <tr key={`${e.source}-${e.fieldName}-${idx}`}>
                          <td className="px-2 py-1">
                            <span
                              className={`rounded px-1.5 py-0.5 font-mono text-[9px] ${
                                e.category === "Currency"
                                  ? "bg-amber-500/20 text-amber-300"
                                  : e.category === "Stats"
                                    ? "bg-emerald-500/20 text-emerald-300"
                                    : "bg-slate-800 text-slate-400"
                              }`}
                            >
                              {e.category}
                            </span>
                          </td>
                          <td className="px-2 py-1 font-mono text-[10px] text-slate-400">
                            {e.source}
                          </td>
                          <td className="px-2 py-1 text-slate-200">{e.fieldName}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </>
            )}
          </div>

          {/* Right: Wolf 1-Shot Live Pair Auto-Locator */}
          <div className="flex flex-col rounded-lg border border-slate-800 bg-[#121620] p-3 lg:col-span-6">
            <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-cyan-200">
              <Sparkles className="h-3.5 w-3.5 text-cyan-400" />
              1-Klik Live Pair Auto-Locator (Tanpa UMS Berulang)
            </h3>
            <p className="mt-0.5 text-[11px] text-slate-400">
              Masukkan <strong>Gold / Nilai Utama</strong> + <strong>Nilai Kedua di dekatnya</strong> (misal HP/MP/Level/EXP) — RINIGTool langsung mencari pasangan Int32 berdekatan dalam 1 kali scan.
            </p>
            <div className="mt-2.5 grid grid-cols-1 gap-2 sm:grid-cols-3">
              <div>
                <label className="block text-[10px] text-slate-400">
                  Nilai Utama (misal Gold)
                </label>
                <input
                  value={wolfPrimary}
                  onChange={(e) => setWolfPrimary(e.target.value)}
                  placeholder="Contoh: 1500"
                  className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-cyan-200"
                />
              </div>
              <div>
                <label className="block text-[10px] text-slate-400">
                  Nilai Pasangan (opsional)
                </label>
                <input
                  value={wolfSecondary}
                  onChange={(e) => setWolfSecondary(e.target.value)}
                  placeholder="Misal: HP / Level"
                  className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-slate-200"
                />
              </div>
              <div>
                <label className="block text-[10px] text-slate-400">
                  Jarak Max (byte)
                </label>
                <input
                  type="number"
                  value={wolfDist}
                  onChange={(e) => setWolfDist(Number(e.target.value) || 1024)}
                  className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-slate-200"
                />
              </div>
            </div>
            <div className="mt-2.5">
              <button
                disabled={locating || !selectedPid}
                onClick={handleWolfLocate}
                className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
              >
                <Zap className="h-3.5 w-3.5" />
                {locating ? "Memindai RAM..." : "Auto-Locate Alamat Live"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* RGSS (XP / VX / VX ACE) MODE */}
      {engineTab === "rgss" && (
        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-cyan-200">
                <Sparkles className="h-3.5 w-3.5 text-cyan-400" />
                RGSS 2n+1 Live Gold Auto-Locator (XP / VX / VX Ace)
              </h3>
              <p className="mt-0.5 text-[11px] text-slate-400">
                Otomatis menghitung encoding Ruby <code>(2n+1)</code> &amp; mencocokkan pasangan <code>@gold + @steps</code> (atau ambil otomatis dari file save <code>.rvdata2/.rvdata/.rxdata</code>).
              </p>
            </div>
            {rgssInfo && (
              <span
                className={`rounded-full border px-3 py-1 font-mono text-[11px] ${
                  rgssInfo.detected
                    ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                    : "border-amber-500/40 bg-amber-500/15 text-amber-300"
                }`}
              >
                {rgssInfo.rgssVersion}{" "}
                {rgssInfo.baseAddress ? `@ ${rgssInfo.baseAddress}` : ""}
              </span>
            )}
          </div>

          <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-4">
            <div>
              <label className="block text-[10px] text-slate-400">
                Gold Saat Ini (kosong = dari Save)
              </label>
              <input
                value={rgssGold}
                onChange={(e) => setRgssGold(e.target.value)}
                placeholder="Contoh: 2500"
                className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-cyan-200"
              />
            </div>
            <div>
              <label className="block text-[10px] text-slate-400">
                Steps / Stat Pasangan (opsional)
              </label>
              <input
                value={rgssSecondary}
                onChange={(e) => setRgssSecondary(e.target.value)}
                placeholder="Contoh: 120"
                className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-slate-200"
              />
            </div>
            <div>
              <label className="block text-[10px] text-slate-400">
                Jarak Max (byte)
              </label>
              <input
                type="number"
                value={rgssDist}
                onChange={(e) => setRgssDist(Number(e.target.value) || 256)}
                className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1.5 font-mono text-xs text-slate-200"
              />
            </div>
            <div className="flex items-end gap-1.5">
              <button
                onClick={async () => {
                  const f = await api.pickSaveFile(
                    "Pilih Save RGSS (.rvdata2 / .rvdata / .rxdata)"
                  );
                  if (f) {
                    setRgssSavePath(f);
                    onNotify(`Save RGSS dipilih: ${f}`, "ok");
                  }
                }}
                className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
              >
                <FileSearch className="h-3.5 w-3.5" /> Pilih Save
              </button>
              <button
                disabled={locating || !selectedPid}
                onClick={handleRgssLocate}
                className="inline-flex flex-1 items-center justify-center gap-1 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
              >
                <Zap className="h-3.5 w-3.5" />
                {locating ? "Scanning..." : "Auto-Locate"}
              </button>
            </div>
          </div>

          {rgssSavePath && (
            <div className="mt-2 truncate font-mono text-[10px] text-emerald-300/90">
              Fingerprint Save: {rgssSavePath}
            </div>
          )}
        </div>
      )}

      {/* Shared Live Candidates Table */}
      <div className="flex flex-1 flex-col overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
        <div className="flex items-center justify-between border-b border-slate-800 bg-[#0e121a] px-3 py-2 text-xs">
          <span className="font-semibold text-slate-200">
            Kandidat Alamat Live ({locateRes?.matches.length ?? 0})
          </span>
          {locateRes && (
            <span className="font-mono text-[11px] text-emerald-300">
              {locateRes.scannedMb.toFixed(1)} MB · {locateRes.durationMs} ms
            </span>
          )}
        </div>

        <div className="flex-1 overflow-auto">
          {!locateRes || locateRes.matches.length === 0 ? (
            <div className="flex h-40 items-center justify-center px-4 text-center text-xs text-slate-500">
              {locateRes?.summary ??
                "Jalankan Auto-Locate untuk menemukan alamat live tanpa scan UMS berulang. Kandidat teratas (jarak byte paling dekat) biasanya adalah alamat asli."}
            </div>
          ) : (
            <table className="w-full text-left text-xs">
              <thead className="sticky top-0 bg-[#0f131c] text-[10px] uppercase text-slate-500">
                <tr>
                  <th className="px-3 py-1.5">Alamat Utama</th>
                  <th className="px-3 py-1.5">Encoding</th>
                  <th className="px-3 py-1.5">Nilai Saat Ini</th>
                  <th className="px-3 py-1.5">Pasangan / Jarak</th>
                  <th className="px-3 py-1.5 text-right">Ubah Live</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/70">
                {locateRes.matches.map((m) => {
                  const draft = writeDrafts[m.address] ?? String(m.currentValue);
                  const enc = (m.encoding === "rgss" ? "rgss" : "i32") as
                    | "rgss"
                    | "i32";
                  return (
                    <tr key={m.address} className="hover:bg-slate-800/30">
                      <td className="px-3 py-1.5 font-mono text-cyan-300">
                        {m.address}
                      </td>
                      <td className="px-3 py-1.5 font-mono text-[10px] uppercase text-slate-400">
                        {m.encoding}
                      </td>
                      <td className="px-3 py-1.5 font-mono font-semibold text-slate-100">
                        {m.currentValue}
                      </td>
                      <td className="px-3 py-1.5 font-mono text-[11px] text-slate-400">
                        {m.secondaryAddress
                          ? `${m.secondaryAddress} (${m.note})`
                          : m.note}
                      </td>
                      <td className="px-3 py-1.5">
                        <div className="flex items-center justify-end gap-1">
                          <input
                            value={draft}
                            onChange={(e) =>
                              setWriteDrafts((prev) => ({
                                ...prev,
                                [m.address]: e.target.value,
                              }))
                            }
                            className="w-24 rounded border border-slate-700 bg-[#0b0d12] px-1.5 py-0.5 font-mono text-xs text-cyan-200"
                          />
                          <button
                            onClick={() => handleLiveWrite(m.address, draft, enc)}
                            className="rounded bg-cyan-500/20 px-2 py-0.5 text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/30"
                          >
                            Set
                          </button>
                          <button
                            onClick={() => {
                              const next = String(m.currentValue + 10000);
                              setWriteDrafts((prev) => ({
                                ...prev,
                                [m.address]: next,
                              }));
                              handleLiveWrite(m.address, next, enc);
                            }}
                            className="rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-300 hover:bg-amber-500/25"
                          >
                            +10k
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
