import { useEffect, useMemo, useState } from "react";
import {
  Camera,
  FileCode2,
  RefreshCw,
  Save,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { api } from "../api";
import type { UniversalSaveView } from "../types";
import {
  extractQuickStatsFromJson,
  setJsonValueAtPath,
  type QuickStatCategory,
} from "../utils/quickStats";

interface Props {
  savePath: string;
  gameId?: string | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
  onBackupCreated?: () => void;
}

export function UniversalEditor({
  savePath,
  gameId,
  onNotify,
  onBackupCreated,
}: Props) {
  const [view, setView] = useState<UniversalSaveView | null>(null);
  const [editorText, setEditorText] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showQuickStats, setShowQuickStats] = useState(true);
  const [quickCat, setQuickCat] = useState<"ALL" | QuickStatCategory>("ALL");

  const load = async () => {
    setLoading(true);
    setError(null);
    setJsonError(null);
    try {
      const res = await api.inspectUniversalSave(savePath);
      setView(res);
      if (res.jsonContent !== null) {
        setEditorText(JSON.stringify(res.jsonContent, null, 2));
      } else if (res.textContent !== null) {
        setEditorText(res.textContent);
      } else {
        setEditorText(res.hexPreview ?? "");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [savePath]);

  const isJsonCodec = view ? view.codec.includes("json") : false;

  const parsedJsonForQuick = useMemo(() => {
    if (!isJsonCodec || !editorText.trim()) return null;
    try {
      return JSON.parse(editorText);
    } catch {
      return null;
    }
  }, [isJsonCodec, editorText]);

  const quickHits = useMemo(() => {
    if (!parsedJsonForQuick) return [];
    return extractQuickStatsFromJson(parsedJsonForQuick, 120);
  }, [parsedJsonForQuick]);

  const filteredQuickHits = useMemo(
    () =>
      quickCat === "ALL"
        ? quickHits
        : quickHits.filter((h) => h.category === quickCat),
    [quickHits, quickCat]
  );

  const handleQuickEdit = (path: (string | number)[], nextVal: number | boolean) => {
    if (!parsedJsonForQuick) return;
    const updated = setJsonValueAtPath(parsedJsonForQuick, path, nextVal);
    setEditorText(JSON.stringify(updated, null, 2));
    if (jsonError) setJsonError(null);
  };

  const handleSave = async () => {
    if (!view || !view.editable) return;
    setSaving(true);
    setJsonError(null);
    try {
      let jsonContent: unknown | null = null;
      let textContent: string | null = null;

      if (isJsonCodec) {
        try {
          jsonContent = JSON.parse(editorText);
        } catch (parseErr) {
          setJsonError(`JSON tidak valid: ${parseErr}`);
          setSaving(false);
          return;
        }
      } else {
        textContent = editorText;
      }

      await api.applyUniversalSave({
        savePath,
        gameId: gameId ?? null,
        codec: view.codec,
        jsonContent,
        textContent,
      });
      onNotify(
        `Save disimpan ulang lewat codec "${view.codec}" (Auto-backup dibuat).`,
        "ok"
      );
      onBackupCreated?.();
      await load();
    } catch (e) {
      onNotify(`Gagal menyimpan file: ${e}`, "err");
    } finally {
      setSaving(false);
    }
  };

  const handleSnapshot = async () => {
    try {
      await api.createManualSnapshot(
        savePath,
        gameId ?? null,
        `Manual Snapshot (${new Date().toLocaleTimeString()})`
      );
      onNotify("Manual snapshot berhasil dibuat di folder portable.", "ok");
      onBackupCreated?.();
    } catch (e) {
      onNotify(`Gagal membuat snapshot: ${e}`, "err");
    }
  };

  if (loading) {
    return (
      <div className="flex h-64 items-center justify-center text-sm text-slate-400">
        Menganalisis codec file save...
      </div>
    );
  }

  if (error || !view) {
    return (
      <div className="rounded-lg border border-rose-500/30 bg-rose-950/20 p-4 text-sm text-rose-200">
        {error ?? "File tidak dapat dibuka."}
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col gap-3">
      {/* Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-[#121620] px-3 py-2">
        <div className="flex items-center gap-2 text-xs">
          <FileCode2 className="h-4 w-4 text-cyan-400" />
          <span className="rounded bg-violet-500/15 px-2 py-0.5 font-mono text-violet-300">
            codec: {view.codec}
          </span>
          <span className="font-mono text-slate-500">
            {(view.sizeBytes / 1024).toFixed(1)} KB
          </span>
          <span className="max-w-md truncate font-mono text-slate-400" title={view.path}>
            {view.path}
          </span>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={handleSnapshot}
            className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/70 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <Camera className="h-3.5 w-3.5" /> Snapshot
          </button>
          <button
            onClick={load}
            className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/70 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Reload
          </button>
          {view.editable && (
            <button
              onClick={handleSave}
              disabled={saving}
              className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-50"
            >
              <Save className="h-3.5 w-3.5" />
              {saving ? "Menyimpan..." : "Backup & Simpan"}
            </button>
          )}
        </div>
      </div>

      {jsonError && (
        <div className="rounded-md border border-rose-500/30 bg-rose-950/30 px-3 py-2 font-mono text-xs text-rose-200">
          {jsonError}
        </div>
      )}

      {!view.editable && (
        <div className="rounded-md border border-amber-500/30 bg-amber-950/20 px-3 py-2 text-xs text-amber-200">
          File ini berformat biner proprietary (read-only hex preview 4 KB pertama). Kamu tetap bisa membuat Snapshot/Backup 1-klik atau menggunakan Universal Memory Scanner di Phase 2.
        </div>
      )}

      {/* v0.11.0: Quick Stats Auto-Detect Panel for JSON / ES3 / Tyrano saves */}
      {isJsonCodec && view.editable && quickHits.length > 0 && (
        <div className="rounded-lg border border-cyan-500/25 bg-[#111723] p-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <button
              onClick={() => setShowQuickStats((v) => !v)}
              className="inline-flex items-center gap-1.5 text-xs font-semibold text-cyan-200"
            >
              <Sparkles className="h-3.5 w-3.5 text-amber-400" />
              Quick Stats Auto-Detect ({quickHits.length} field ditemukan)
              <span className="font-mono text-[10px] text-slate-400">
                {showQuickStats ? "▾" : "▸"}
              </span>
            </button>
            {showQuickStats && (
              <div className="flex items-center gap-1 text-[10px]">
                {(["ALL", "Currency", "Stats", "Unlock"] as const).map((c) => (
                  <button
                    key={c}
                    onClick={() => setQuickCat(c)}
                    className={`rounded border px-2 py-0.5 font-medium ${
                      quickCat === c
                        ? "border-cyan-500/50 bg-cyan-500/20 text-cyan-200"
                        : "border-slate-800 bg-[#0b0d12] text-slate-400 hover:text-slate-200"
                    }`}
                  >
                    {c === "ALL" ? "Semua" : c}
                  </button>
                ))}
              </div>
            )}
          </div>

          {showQuickStats && (
            <div className="mt-2 grid max-h-44 grid-cols-1 gap-1.5 overflow-auto pr-1 md:grid-cols-2 xl:grid-cols-3">
              {filteredQuickHits.slice(0, 60).map((hit) => (
                <div
                  key={hit.pathLabel}
                  className="flex items-center justify-between gap-2 rounded border border-slate-800/90 bg-[#0b0f17] px-2.5 py-1.5 text-xs"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1">
                      <span
                        className={`rounded px-1 py-0.2 font-mono text-[9px] ${
                          hit.category === "Currency"
                            ? "bg-amber-500/20 text-amber-300"
                            : hit.category === "Stats"
                              ? "bg-emerald-500/20 text-emerald-300"
                              : "bg-violet-500/20 text-violet-300"
                        }`}
                      >
                        {hit.category}
                      </span>
                      <span
                        className="truncate font-mono text-[11px] font-medium text-slate-200"
                        title={hit.pathLabel}
                      >
                        {hit.key}
                      </span>
                    </div>
                    <div
                      className="truncate font-mono text-[9px] text-slate-500"
                      title={hit.pathLabel}
                    >
                      {hit.pathLabel}
                    </div>
                  </div>

                  {hit.valueType === "boolean" ? (
                    <button
                      onClick={() => handleQuickEdit(hit.path, !hit.value)}
                      className={`shrink-0 rounded px-2 py-0.5 font-mono text-[10px] font-semibold ${
                        hit.value
                          ? "bg-emerald-500/20 text-emerald-300"
                          : "bg-slate-800 text-slate-400"
                      }`}
                    >
                      {hit.value ? "TRUE" : "FALSE"}
                    </button>
                  ) : (
                    <div className="flex shrink-0 items-center gap-1">
                      <input
                        type="number"
                        value={hit.value as number}
                        onChange={(e) => {
                          const n = Number(e.target.value);
                          if (!Number.isNaN(n)) handleQuickEdit(hit.path, n);
                        }}
                        className="w-20 rounded border border-slate-700 bg-[#121620] px-1.5 py-0.5 font-mono text-[11px] text-cyan-200"
                      />
                      <button
                        onClick={() =>
                          handleQuickEdit(hit.path, (hit.value as number) + 10000)
                        }
                        className="rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] text-amber-300 hover:bg-amber-500/25"
                        title="Tambah +10,000"
                      >
                        +10k
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      <div className="relative flex-1 overflow-hidden rounded-lg border border-slate-800 bg-[#0d1017]">
        <textarea
          value={editorText}
          readOnly={!view.editable}
          onChange={(e) => {
            setEditorText(e.target.value);
            if (jsonError) setJsonError(null);
          }}
          spellCheck={false}
          className="h-full w-full resize-none bg-transparent p-3 font-mono text-xs leading-relaxed text-slate-200 focus:outline-none"
        />
      </div>

      <div className="flex items-center justify-between text-[11px] text-slate-500">
        <span>
          Universal Save Inspector otomatis mendeteksi JSON, Base64, Gzip, Zlib, Deflate, LZString, &amp; teks polos.
        </span>
        <span className="inline-flex items-center gap-1 text-emerald-400/90">
          <ShieldCheck className="h-3.5 w-3.5" /> Auto-Backup Wajib Aktif
        </span>
      </div>
    </div>
  );
}
