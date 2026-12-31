import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Cpu,
  Download,
  ExternalLink,
  FolderOpen,
  KeyRound,
  PackageCheck,
  RefreshCw,
  Save,
  Search,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import type {
  BepInExStatus,
  SaveFileCandidate,
  UnityInfo,
  UnityPrefEntry,
} from "../types";
import { classifyQuickKey } from "../utils/quickStats";

interface Props {
  installDir: string;
  unityInfo: UnityInfo;
  saveFiles: SaveFileCandidate[];
  onOpenSaveFile: (path: string) => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function UnityEditor({
  installDir,
  unityInfo,
  saveFiles,
  onOpenSaveFile,
  onNotify,
}: Props) {
  const [tab, setTab] = useState<"saves" | "bepinex">("saves");

  // Registry PlayerPrefs State
  const [company, setCompany] = useState(unityInfo.companyName ?? "");
  const [product, setProduct] = useState(unityInfo.productName ?? "");
  const [regPath, setRegPath] = useState<string | null>(null);
  const [entries, setEntries] = useState<UnityPrefEntry[]>([]);
  const [origMap, setOrigMap] = useState<Map<string, string>>(new Map());
  const [loading, setLoading] = useState(false);
  const [regError, setRegError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [saving, setSaving] = useState(false);

  // Phase 2: BepInEx & UnityExplorer Auto-Installer State
  const [bepStatus, setBepStatus] = useState<BepInExStatus | null>(null);
  const [bepBusy, setBepBusy] = useState<string | null>(null);

  const loadBepInEx = async () => {
    try {
      const st = await api.unityBepinexInspect(installDir);
      setBepStatus(st);
    } catch (e) {
      onNotify(`Gagal membaca status BepInEx: ${e}`, "err");
    }
  };

  const loadPrefs = async (c: string, p: string) => {
    if (!c.trim() || !p.trim()) return;
    setLoading(true);
    setRegError(null);
    try {
      const bundle = await api.readUnityPrefs(c, p);
      setRegPath(bundle.registryPath);
      setEntries(bundle.entries);
      setOrigMap(new Map(bundle.entries.map((e) => [e.rawKey, e.value])));
    } catch (e) {
      setEntries([]);
      setRegPath(null);
      setRegError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    setCompany(unityInfo.companyName ?? "");
    setProduct(unityInfo.productName ?? "");
    if (unityInfo.companyName && unityInfo.productName) {
      loadPrefs(unityInfo.companyName, unityInfo.productName);
    }
    loadBepInEx();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [unityInfo, installDir]);

  const modifiedEntries = useMemo(
    () =>
      entries.filter(
        (e) => e.valueType !== "binary" && origMap.get(e.rawKey) !== e.value
      ),
    [entries, origMap]
  );

  const quickPrefEntries = useMemo(
    () =>
      entries
        .filter(
          (e) =>
            e.valueType !== "binary" && classifyQuickKey(e.displayKey) !== null
        )
        .slice(0, 24),
    [entries]
  );

  const filteredEntries = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return entries;
    return entries.filter(
      (e) =>
        e.displayKey.toLowerCase().includes(q) ||
        e.value.toLowerCase().includes(q)
    );
  }, [entries, search]);

  const handleSavePrefs = async () => {
    if (modifiedEntries.length === 0) {
      onNotify("Tidak ada perubahan PlayerPrefs untuk disimpan.", "err");
      return;
    }
    setSaving(true);
    try {
      const backupFile = await api.writeUnityPrefs(
        company,
        product,
        modifiedEntries.map((e) => ({
          rawKey: e.rawKey,
          valueType: e.valueType,
          value: e.value,
        }))
      );
      onNotify(
        `PlayerPrefs disimpan (${modifiedEntries.length} key). Backup: ${backupFile}`,
        "ok"
      );
      await loadPrefs(company, product);
    } catch (e) {
      onNotify(`Gagal menulis PlayerPrefs: ${e}`, "err");
    } finally {
      setSaving(false);
    }
  };

  const handleInstallBepInEx = async () => {
    setBepBusy("Mengunduh & memasang BepInEx resmi dari GitHub...");
    try {
      const st = await api.unityBepinexInstall(installDir);
      setBepStatus(st);
      onNotify(
        `BepInEx ${st.installedVersion ?? ""} berhasil dipasang! Jalankan game sekali untuk inisialisasi.`,
        "ok"
      );
    } catch (e) {
      onNotify(`Install BepInEx gagal: ${e}`, "err");
    } finally {
      setBepBusy(null);
    }
  };

  const handleUninstallBepInEx = async () => {
    setBepBusy("Menghapus BepInEx dari folder game...");
    try {
      const st = await api.unityBepinexUninstall(installDir);
      setBepStatus(st);
      onNotify("BepInEx berhasil dibersihkan dari folder game.", "ok");
    } catch (e) {
      onNotify(`Uninstall BepInEx gagal: ${e}`, "err");
    } finally {
      setBepBusy(null);
    }
  };

  const handleInstallUnityExplorer = async () => {
    setBepBusy("Mengunduh & memasang UnityExplorer ke BepInEx/plugins/...");
    try {
      const st = await api.unityExplorerInstall(installDir);
      setBepStatus(st);
      onNotify(
        "UnityExplorer berhasil dipasang! Tekan F7 di dalam game untuk membuka panel UnityExplorer.",
        "ok"
      );
    } catch (e) {
      onNotify(`Install UnityExplorer gagal: ${e}`, "err");
    } finally {
      setBepBusy(null);
    }
  };

  const handleTogglePlugin = async (fileName: string, enable: boolean) => {
    try {
      const st = await api.unityBepinexTogglePlugin(installDir, fileName, enable);
      setBepStatus(st);
      onNotify(
        `Plugin ${fileName} ${enable ? "diaktifkan" : "dinonaktifkan"}.`,
        "ok"
      );
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  return (
    <div className="flex h-full flex-col gap-3 overflow-auto pr-1">
      {/* Unity Diagnostic Banner */}
      <div className="grid grid-cols-1 gap-2.5 md:grid-cols-3">
        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
          <div className="flex items-center gap-1.5 text-[11px] uppercase tracking-wider text-slate-400">
            <Cpu className="h-3.5 w-3.5 text-cyan-400" /> Runtime &amp; Arch
          </div>
          <div className="mt-1 flex items-center gap-2">
            <span className="text-sm font-semibold text-slate-100">
              Unity {bepStatus?.backend ?? unityInfo.backend} ({bepStatus?.arch ?? "x64"})
            </span>
            <span
              className={`rounded px-2 py-0.5 text-[11px] font-medium ${
                bepStatus?.bepinexInstalled
                  ? "bg-emerald-500/15 text-emerald-300"
                  : "bg-slate-800 text-slate-400"
              }`}
            >
              {bepStatus?.bepinexInstalled ? "BepInEx Aktif" : "BepInEx Belum Ada"}
            </span>
          </div>
        </div>

        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
          <div className="flex items-center gap-1.5 text-[11px] uppercase tracking-wider text-slate-400">
            <Box className="h-3.5 w-3.5 text-violet-400" /> App Info
          </div>
          <div className="mt-1 truncate text-xs font-mono text-slate-200">
            {unityInfo.companyName ?? "?"} / {unityInfo.productName ?? "?"}
          </div>
        </div>

        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
          <div className="flex items-center gap-1.5 text-[11px] uppercase tracking-wider text-slate-400">
            <FolderOpen className="h-3.5 w-3.5 text-amber-400" /> LocalLow Save Dir
          </div>
          <div
            className="mt-1 truncate text-xs font-mono text-slate-300"
            title={unityInfo.locallowSaveDir ?? "Tidak ditemukan"}
          >
            {unityInfo.locallowSaveDir ?? "Tidak ditemukan di LocalLow"}
          </div>
        </div>
      </div>

      {/* Unity Workspace Sub-tabs */}
      <div className="flex items-center gap-1 border-b border-slate-800 pb-1">
        <button
          onClick={() => setTab("saves")}
          className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium ${
            tab === "saves"
              ? "bg-slate-800 text-cyan-300"
              : "text-slate-400 hover:text-slate-200"
          }`}
        >
          <KeyRound className="h-3.5 w-3.5" /> Save Files &amp; PlayerPrefs
        </button>
        <button
          onClick={() => setTab("bepinex")}
          className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium ${
            tab === "bepinex"
              ? "bg-slate-800 text-violet-300"
              : "text-slate-400 hover:text-slate-200"
          }`}
        >
          <PackageCheck className="h-3.5 w-3.5" /> BepInEx &amp; UnityExplorer Auto-Installer
        </button>
      </div>

      {/* TAB A: Save Files + PlayerPrefs */}
      {tab === "saves" && (
        <>
          <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
            <div className="mb-2 flex items-center justify-between">
              <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                File Save Terdeteksi (JSON / ES3 / XML / SAV) — {saveFiles.length} file
              </h3>
            </div>
            {saveFiles.length === 0 ? (
              <p className="text-xs text-slate-500">
                Belum ada file save ditemukan otomatis. Kamu juga bisa drag &amp; drop file save langsung ke jendela RINIGTool.
              </p>
            ) : (
              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                {saveFiles.slice(0, 16).map((sf) => (
                  <button
                    key={sf.path}
                    onClick={() => onOpenSaveFile(sf.path)}
                    className="flex items-center justify-between rounded-md border border-slate-800 bg-[#0d1017] px-2.5 py-2 text-left hover:border-cyan-500/40 hover:bg-slate-800/40"
                  >
                    <div className="min-w-0">
                      <div className="truncate text-xs font-medium text-slate-200">
                        {sf.fileName}
                      </div>
                      <div className="truncate font-mono text-[10px] text-slate-500">
                        {sf.formatHint} · {(sf.sizeBytes / 1024).toFixed(1)} KB
                      </div>
                    </div>
                    <span className="ml-2 shrink-0 rounded bg-cyan-500/15 px-2 py-0.5 text-[10px] text-cyan-300">
                      Edit
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="flex flex-1 flex-col rounded-lg border border-slate-800 bg-[#121620] p-3">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-2.5">
              <div>
                <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-slate-200">
                  <KeyRound className="h-3.5 w-3.5 text-cyan-400" /> Unity Registry PlayerPrefs Editor
                </h3>
                {regPath && (
                  <p className="mt-0.5 font-mono text-[11px] text-slate-500">{regPath}</p>
                )}
              </div>
              <div className="flex items-center gap-2">
                <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400/90">
                  <ShieldCheck className="h-3.5 w-3.5" /> JSON Snapshot sebelum tulis
                </span>
                <button
                  onClick={handleSavePrefs}
                  disabled={saving || modifiedEntries.length === 0}
                  className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
                >
                  <Save className="h-3.5 w-3.5" /> Simpan ({modifiedEntries.length})
                </button>
              </div>
            </div>

            <div className="mt-2.5 flex flex-wrap items-center gap-2">
              <input
                value={company}
                onChange={(e) => setCompany(e.target.value)}
                placeholder="CompanyName"
                className="w-44 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1 text-xs text-slate-200"
              />
              <input
                value={product}
                onChange={(e) => setProduct(e.target.value)}
                placeholder="ProductName"
                className="w-44 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1 text-xs text-slate-200"
              />
              <button
                onClick={() => loadPrefs(company, product)}
                className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-200 hover:bg-slate-700"
              >
                <RefreshCw className="h-3 w-3" /> Baca Registry
              </button>

              <div className="relative ml-auto flex-1 max-w-xs">
                <Search className="absolute left-2.5 top-1.5 h-3.5 w-3.5 text-slate-500" />
                <input
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="Filter key PlayerPrefs..."
                  className="w-full rounded border border-slate-700 bg-[#0b0d12] py-1 pl-8 pr-2.5 text-xs text-slate-200"
                />
              </div>
            </div>

            {loading && (
              <div className="py-8 text-center text-xs text-slate-400">
                Membaca Registry PlayerPrefs...
              </div>
            )}

            {!loading && regError && (
              <div className="mt-3 rounded border border-amber-500/20 bg-amber-950/20 p-3 text-xs text-amber-200">
                {regError}
              </div>
            )}

            {/* v0.11.0: Quick Stats Auto-Detect strip for Unity PlayerPrefs */}
            {!loading && quickPrefEntries.length > 0 && (
              <div className="mt-2.5 rounded-lg border border-cyan-500/25 bg-[#0e1420] p-2.5">
                <div className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold text-cyan-200">
                  <Sparkles className="h-3.5 w-3.5 text-amber-400" />
                  Quick Stats Auto-Detect (PlayerPrefs — {quickPrefEntries.length} key penting)
                </div>
                <div className="grid max-h-36 grid-cols-1 gap-1.5 overflow-auto pr-1 md:grid-cols-2">
                  {quickPrefEntries.map((entry) => {
                    const cat = classifyQuickKey(entry.displayKey);
                    const isNum = entry.valueType === "int" || entry.valueType === "float";
                    return (
                      <div
                        key={entry.rawKey}
                        className="flex items-center justify-between gap-2 rounded border border-slate-800 bg-[#0b0e16] px-2 py-1 text-xs"
                      >
                        <div className="min-w-0">
                          <span
                            className={`mr-1 rounded px-1 py-0.2 font-mono text-[9px] ${
                              cat === "Currency"
                                ? "bg-amber-500/20 text-amber-300"
                                : cat === "Stats"
                                  ? "bg-emerald-500/20 text-emerald-300"
                                  : "bg-violet-500/20 text-violet-300"
                            }`}
                          >
                            {cat}
                          </span>
                          <span
                            className="truncate font-mono text-[11px] text-slate-200"
                            title={entry.displayKey}
                          >
                            {entry.displayKey}
                          </span>
                        </div>
                        <div className="flex shrink-0 items-center gap-1">
                          <input
                            value={entry.value}
                            onChange={(e) =>
                              setEntries((prev) =>
                                prev.map((item) =>
                                  item.rawKey === entry.rawKey
                                    ? { ...item, value: e.target.value }
                                    : item
                                )
                              )
                            }
                            className="w-24 rounded border border-slate-700 bg-[#121620] px-1.5 py-0.5 font-mono text-[11px] text-cyan-200"
                          />
                          {isNum && (
                            <button
                              onClick={() => {
                                const n = Number(entry.value) || 0;
                                setEntries((prev) =>
                                  prev.map((item) =>
                                    item.rawKey === entry.rawKey
                                      ? { ...item, value: String(n + 10000) }
                                      : item
                                  )
                                );
                              }}
                              className="rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-300 hover:bg-amber-500/25"
                            >
                              +10k
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {!loading && !regError && (
              <div className="mt-2.5 max-h-80 overflow-auto rounded border border-slate-800 bg-[#0b0d12]">
                <table className="w-full text-left text-xs">
                  <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
                    <tr>
                      <th className="px-3 py-1.5">Key</th>
                      <th className="px-3 py-1.5 w-20">Tipe</th>
                      <th className="px-3 py-1.5">Value</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-800/60">
                    {filteredEntries.length === 0 && (
                      <tr>
                        <td colSpan={3} className="px-3 py-5 text-center text-slate-500">
                          Tidak ada key PlayerPrefs yang cocok.
                        </td>
                      </tr>
                    )}
                    {filteredEntries.map((entry) => {
                      const dirty =
                        entry.valueType !== "binary" &&
                        origMap.get(entry.rawKey) !== entry.value;
                      return (
                        <tr
                          key={entry.rawKey}
                          className={dirty ? "bg-cyan-950/25" : "hover:bg-slate-800/25"}
                        >
                          <td className="px-3 py-1.5 font-mono text-slate-200">
                            {entry.displayKey}
                          </td>
                          <td className="px-3 py-1.5">
                            <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
                              {entry.valueType}
                            </span>
                          </td>
                          <td className="px-3 py-1.5">
                            {entry.valueType === "binary" ? (
                              <span className="font-mono text-[11px] text-slate-500">
                                {entry.value.slice(0, 64)}
                              </span>
                            ) : (
                              <input
                                value={entry.value}
                                onChange={(e) => {
                                  const nextVal = e.target.value;
                                  setEntries((prev) =>
                                    prev.map((x) =>
                                      x.rawKey === entry.rawKey
                                        ? { ...x, value: nextVal }
                                        : x
                                    )
                                  );
                                }}
                                className="w-full rounded border border-slate-700/80 bg-[#121620] px-2 py-0.5 font-mono text-xs text-cyan-200 focus:border-cyan-500 focus:outline-none"
                              />
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </>
      )}

      {/* TAB B: BepInEx Full Auto-Installer + UnityExplorer + Plugin Manager */}
      {tab === "bepinex" && bepStatus && (
        <div className="space-y-3">
          {bepBusy && (
            <div className="rounded-lg border border-cyan-500/40 bg-cyan-950/30 px-3.5 py-2.5 text-xs text-cyan-200">
              {bepBusy}
            </div>
          )}

          {/* Installer Action Card */}
          <div className="rounded-lg border border-slate-800 bg-[#121620] p-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold text-slate-100">
                  BepInEx Auto-Installer ({bepStatus.backend} · {bepStatus.arch})
                </h3>
                <p className="mt-0.5 text-xs text-slate-400">
                  {bepStatus.bepinexInstalled
                    ? `Terpasang${bepStatus.installedVersion ? `: ${bepStatus.installedVersion}` : ""}. Manifest disimpan agar uninstall 100% bersih.`
                    : "Otomatis memilih rilis resmi BepInEx 5 (Mono) atau BepInEx 6 (IL2CPP) sesuai arsitektur game."}
                </p>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {!bepStatus.bepinexInstalled ? (
                  <button
                    onClick={handleInstallBepInEx}
                    disabled={!!bepBusy}
                    className="inline-flex items-center gap-1.5 rounded-md bg-violet-500 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-violet-400 disabled:opacity-50"
                  >
                    <Download className="h-3.5 w-3.5" /> 1-Klik Install BepInEx
                  </button>
                ) : (
                  <>
                    {!bepStatus.unityExplorerInstalled && (
                      <button
                        onClick={handleInstallUnityExplorer}
                        disabled={!!bepBusy}
                        className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-50"
                      >
                        <Sparkles className="h-3.5 w-3.5" /> 1-Klik Install UnityExplorer
                      </button>
                    )}
                    <button
                      onClick={() => api.openInExplorer(bepStatus.pluginsDir)}
                      className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
                    >
                      <ExternalLink className="h-3.5 w-3.5" /> Buka Folder Plugins
                    </button>
                    <button
                      onClick={handleUninstallBepInEx}
                      disabled={!!bepBusy}
                      className="inline-flex items-center gap-1 rounded-md border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-xs text-rose-200 hover:bg-rose-500/20 disabled:opacity-50"
                    >
                      <Trash2 className="h-3.5 w-3.5" /> Uninstall Bersih
                    </button>
                  </>
                )}
              </div>
            </div>
          </div>

          {/* Plugins Manager */}
          <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
            <div className="mb-2 flex items-center justify-between">
              <h4 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                Installed Plugins ({bepStatus.plugins.length})
              </h4>
              <button
                onClick={loadBepInEx}
                className="inline-flex items-center gap-1 text-[11px] text-cyan-400 hover:underline"
              >
                <RefreshCw className="h-3 w-3" /> Refresh
              </button>
            </div>

            {bepStatus.plugins.length === 0 ? (
              <p className="py-4 text-center text-xs text-slate-500">
                Belum ada plugin `.dll` di folder `BepInEx/plugins/`.
              </p>
            ) : (
              <div className="divide-y divide-slate-800/70 rounded border border-slate-800 bg-[#0d1017]">
                {bepStatus.plugins.map((pl) => (
                  <div
                    key={pl.path}
                    className="flex items-center justify-between px-3 py-2 text-xs"
                  >
                    <div>
                      <div className="font-mono text-slate-200">{pl.fileName}</div>
                      <div className="font-mono text-[10px] text-slate-500">
                        {(pl.sizeBytes / 1024).toFixed(1)} KB
                      </div>
                    </div>
                    <button
                      onClick={() => handleTogglePlugin(pl.fileName, !pl.enabled)}
                      className={`rounded px-2.5 py-1 font-mono text-[10px] font-semibold ${
                        pl.enabled
                          ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40"
                          : "bg-slate-800 text-slate-400 border border-slate-700"
                      }`}
                    >
                      {pl.enabled ? "ENABLED" : "DISABLED"}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* LogOutput.log Tail */}
          {bepStatus.logTail && (
            <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
              <h4 className="mb-1.5 text-xs font-semibold uppercase tracking-wider text-slate-400">
                BepInEx LogOutput.log (40 baris terakhir)
              </h4>
              <pre className="max-h-48 overflow-auto rounded bg-[#0b0d12] p-2.5 font-mono text-[10px] text-slate-300">
                {bepStatus.logTail}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
