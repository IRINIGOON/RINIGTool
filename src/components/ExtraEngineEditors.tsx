import { useEffect, useMemo, useState } from "react";
import {
  Coins,
  FolderOpen,
  RefreshCw,
  Save,
  Search,
  ShieldCheck,
  Sliders,
  ToggleLeft,
  Users,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  GodotConfigEntry,
  GodotProjectSaves,
  GvasProperty,
  GvasSaveView,
  RgssActorView,
  RgssSaveView,
  WolfIntMatch,
  WolfSaveView,
} from "../types";

interface CommonProps {
  savePath: string;
  gameId?: string | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
  onBackupCreated?: () => void;
}

// ============================================================================
// 1. RPG Maker XP / VX / VX Ace (Ruby Marshal 4.8) Editor
// ============================================================================
export function RgssEditor({
  savePath,
  gameId,
  onNotify,
  onBackupCreated,
}: CommonProps) {
  const [view, setView] = useState<RgssSaveView | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [tab, setTab] = useState<"party" | "switches" | "variables">("party");

  const [gold, setGold] = useState(0);
  const [steps, setSteps] = useState(0);
  const [actors, setActors] = useState<RgssActorView[]>([]);
  const [switches, setSwitches] = useState<{ id: number; value: boolean }[]>([]);
  const [variables, setVariables] = useState<{ id: number; value: number }[]>([]);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api.loadRgssSave(savePath);
      setView(res);
      setGold(res.gold);
      setSteps(res.steps);
      setActors(res.actors.map((a) => ({ ...a })));
      setSwitches(res.switches.map((s) => ({ ...s })));
      setVariables(res.variables.map((v) => ({ ...v })));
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

  const handleSave = async () => {
    if (!view) return;
    setSaving(true);
    try {
      await api.applyRgssPatch(savePath, gameId ?? null, {
        gold: gold !== view.gold ? gold : null,
        steps: steps !== view.steps ? steps : null,
        actors: actors.map((a) => ({
          id: a.id,
          level: a.level,
          hp: a.hp,
          mp: a.mp,
          exp: a.exp,
        })),
        switches,
        variables,
      });
      onNotify("Save RGSS berhasil diperbarui & diverifikasi (Auto-backup dibuat).", "ok");
      onBackupCreated?.();
      await load();
    } catch (e) {
      onNotify(`Gagal menyimpan save RGSS: ${e}`, "err");
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <div className="flex h-64 items-center justify-center text-xs text-slate-400">
        Mendekode stream Ruby Marshal 4.8...
      </div>
    );
  }
  if (error || !view) {
    return (
      <div className="rounded-lg border border-rose-500/30 bg-rose-950/20 p-4 text-xs text-rose-200">
        {error ?? "Gagal membaca file RGSS."}
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-[#121620] px-3 py-2">
        <div className="flex items-center gap-2 text-xs">
          <span className="rounded bg-amber-500/15 px-2 py-0.5 font-mono text-amber-300">
            {view.variant}
          </span>
          <span className="font-mono text-[11px] text-slate-500">
            {view.streamCount} stream
          </span>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={() => setGold(9999999)}
            className="inline-flex items-center gap-1 rounded border border-amber-500/30 bg-amber-500/10 px-2.5 py-1 text-xs text-amber-200 hover:bg-amber-500/20"
          >
            <Zap className="h-3 w-3" /> Max Gold
          </button>
          <button
            onClick={load}
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Reload
          </button>
          <button
            onClick={handleSave}
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" /> {saving ? "Menyimpan..." : "Backup & Simpan"}
          </button>
        </div>
      </div>

      <div className="flex items-center gap-1 border-b border-slate-800 pb-1 text-xs">
        {(
          [
            ["party", `Party & Gold (${actors.length})`, Users],
            ["switches", `Switches (${switches.length})`, ToggleLeft],
            ["variables", `Variables (${variables.length})`, Sliders],
          ] as const
        ).map(([id, label, Icon]) => (
          <button
            key={id}
            onClick={() => setTab(id)}
            className={`inline-flex items-center gap-1.5 rounded px-3 py-1.5 font-medium ${
              tab === id
                ? "bg-slate-800 text-cyan-300"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            <Icon className="h-3.5 w-3.5" /> {label}
          </button>
        ))}
        <span className="ml-auto inline-flex items-center gap-1 text-[11px] text-emerald-400/90">
          <ShieldCheck className="h-3.5 w-3.5" /> Round-Trip Safe &amp; Auto-Backup
        </span>
      </div>

      <div className="flex-1 overflow-auto pr-1">
        {tab === "party" && (
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
                <label className="flex items-center gap-1 text-xs text-slate-400">
                  <Coins className="h-3.5 w-3.5 text-amber-400" /> Party Gold
                </label>
                <input
                  type="number"
                  value={gold}
                  onChange={(e) => setGold(Number(e.target.value) || 0)}
                  className="mt-1 w-full rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-sm text-amber-200"
                />
              </div>
              <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
                <label className="text-xs text-slate-400">Steps</label>
                <input
                  type="number"
                  value={steps}
                  onChange={(e) => setSteps(Number(e.target.value) || 0)}
                  className="mt-1 w-full rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-sm text-slate-200"
                />
              </div>
            </div>

            {actors.map((a, idx) => (
              <div
                key={a.id}
                className="rounded-lg border border-slate-800 bg-[#121620] p-3"
              >
                <div className="mb-2 text-sm font-semibold text-slate-100">
                  #{a.id} {a.name}
                </div>
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {(
                    [
                      ["Level", "level"],
                      ["HP", "hp"],
                      ["MP / SP", "mp"],
                      ["EXP", "exp"],
                    ] as const
                  ).map(([label, key]) => (
                    <div key={key}>
                      <label className="text-[11px] text-slate-400">{label}</label>
                      <input
                        type="number"
                        value={a[key]}
                        onChange={(e) => {
                          const v = Number(e.target.value) || 0;
                          setActors((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, [key]: v } : x))
                          );
                        }}
                        className="mt-0.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-xs text-cyan-200"
                      />
                    </div>
                  ))}
                </div>
              </div>
            ))}
          </div>
        )}

        {tab === "switches" && (
          <div className="rounded-lg border border-slate-800 bg-[#121620]">
            <table className="w-full text-left text-xs">
              <tbody className="divide-y divide-slate-800/60">
                {switches.map((sw) => (
                  <tr key={sw.id}>
                    <td className="px-3 py-1.5 font-mono text-slate-400">
                      Switch #{String(sw.id).padStart(4, "0")}
                    </td>
                    <td className="px-3 py-1.5 text-right">
                      <button
                        onClick={() =>
                          setSwitches((prev) =>
                            prev.map((x) =>
                              x.id === sw.id ? { ...x, value: !x.value } : x
                            )
                          )
                        }
                        className={`rounded px-2.5 py-0.5 font-mono text-[10px] font-bold ${
                          sw.value
                            ? "bg-emerald-500/20 text-emerald-300"
                            : "bg-slate-800 text-slate-400"
                        }`}
                      >
                        {sw.value ? "ON" : "OFF"}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {tab === "variables" && (
          <div className="rounded-lg border border-slate-800 bg-[#121620]">
            <table className="w-full text-left text-xs">
              <tbody className="divide-y divide-slate-800/60">
                {variables.map((v) => (
                  <tr key={v.id}>
                    <td className="px-3 py-1.5 font-mono text-slate-400">
                      Variable #{String(v.id).padStart(4, "0")}
                    </td>
                    <td className="px-3 py-1.5 text-right w-40">
                      <input
                        type="number"
                        value={v.value}
                        onChange={(e) => {
                          const nv = Number(e.target.value) || 0;
                          setVariables((prev) =>
                            prev.map((x) => (x.id === v.id ? { ...x, value: nv } : x))
                          );
                        }}
                        className="w-32 rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 font-mono text-xs text-cyan-200"
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}

// ============================================================================
// 2. Unreal Engine 4 / 5 GVAS (.sav) Binary Property Editor
// ============================================================================
export function GvasEditor({
  savePath,
  gameId,
  onNotify,
  onBackupCreated,
}: CommonProps) {
  const [view, setView] = useState<GvasSaveView | null>(null);
  const [props, setProps] = useState<GvasProperty[]>([]);
  const [origMap, setOrigMap] = useState<Map<string, string>>(new Map());
  const [search, setSearch] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await api.loadGvasSave(savePath);
      setView(res);
      setProps(res.properties.map((p) => ({ ...p })));
      setOrigMap(new Map(res.properties.map((p) => [p.id, p.value])));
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

  const modified = useMemo(
    () => props.filter((p) => origMap.get(p.id) !== p.value),
    [props, origMap]
  );

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return props;
    return props.filter(
      (p) =>
        p.path.toLowerCase().includes(q) ||
        p.value.toLowerCase().includes(q) ||
        p.propType.toLowerCase().includes(q)
    );
  }, [props, search]);

  const handleSave = async () => {
    if (modified.length === 0) {
      onNotify("Belum ada property GVAS yang diubah.", "err");
      return;
    }
    setSaving(true);
    try {
      await api.applyGvasPatches(
        savePath,
        gameId ?? null,
        modified.map((m) => ({
          propType: m.propType,
          valueOffset: m.valueOffset,
          valueLen: m.valueLen,
          sizeOffset: m.sizeOffset,
          newValue: m.value,
        }))
      );
      onNotify(
        `Berhasil menambal ${modified.length} property Unreal GVAS (Auto-backup dibuat).`,
        "ok"
      );
      onBackupCreated?.();
      await load();
    } catch (e) {
      onNotify(`Gagal menyimpan GVAS: ${e}`, "err");
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <div className="flex h-64 items-center justify-center text-xs text-slate-400">
        Mem-parsing binary Unreal Engine GVAS...
      </div>
    );
  }
  if (error || !view) {
    return (
      <div className="rounded-lg border border-amber-500/30 bg-amber-950/20 p-4 text-xs text-amber-200">
        <div className="font-semibold">Bukan file GVAS standar / terkompresi</div>
        <div className="mt-1 font-mono text-[11px] opacity-80">{error}</div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-[#121620] p-3">
        <div>
          <div className="flex items-center gap-2 text-xs">
            <span className="rounded bg-blue-500/15 px-2 py-0.5 font-mono text-blue-300">
              Unreal GVAS v{view.saveGameVersion}
            </span>
            <span className="font-mono text-slate-400">{view.engineVersion}</span>
          </div>
          <div className="mt-1 font-mono text-[11px] text-slate-500">
            Class: {view.saveGameClass}
          </div>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={load}
            className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Reload
          </button>
          <button
            onClick={handleSave}
            disabled={saving || modified.length === 0}
            className="inline-flex items-center gap-1.5 rounded bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-40"
          >
            <Save className="h-3.5 w-3.5" /> Backup &amp; Patch ({modified.length})
          </button>
        </div>
      </div>

      <div className="relative">
        <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
        <input
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={`Cari dari ${props.length} property GVAS (misal: Gold, Health, Level, Ammo)...`}
          className="w-full rounded-md border border-slate-800 bg-[#121620] py-1.5 pl-8 pr-3 text-xs text-slate-200"
        />
      </div>

      <div className="flex-1 overflow-auto rounded-lg border border-slate-800 bg-[#121620]">
        <table className="w-full text-left text-xs">
          <thead className="sticky top-0 border-b border-slate-800 bg-[#0e121a] text-slate-400">
            <tr>
              <th className="px-3 py-2">Property Path</th>
              <th className="px-3 py-2 w-32">Tipe</th>
              <th className="px-3 py-2 w-56">Value</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/60">
            {filtered.map((p) => {
              const dirty = origMap.get(p.id) !== p.value;
              return (
                <tr key={p.id} className={dirty ? "bg-cyan-950/25" : "hover:bg-slate-800/30"}>
                  <td className="px-3 py-1.5 font-mono text-slate-200">{p.path}</td>
                  <td className="px-3 py-1.5">
                    <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
                      {p.propType.replace("Property", "")}
                    </span>
                  </td>
                  <td className="px-3 py-1.5">
                    {p.propType === "BoolProperty" ? (
                      <button
                        onClick={() =>
                          setProps((prev) =>
                            prev.map((x) =>
                              x.id === p.id
                                ? { ...x, value: x.value === "true" ? "false" : "true" }
                                : x
                            )
                          )
                        }
                        className={`rounded px-2.5 py-0.5 font-mono text-[10px] font-bold ${
                          p.value === "true"
                            ? "bg-emerald-500/20 text-emerald-300"
                            : "bg-slate-800 text-slate-400"
                        }`}
                      >
                        {p.value.toUpperCase()}
                      </button>
                    ) : (
                      <input
                        value={p.value}
                        onChange={(e) => {
                          const nv = e.target.value;
                          setProps((prev) =>
                            prev.map((x) => (x.id === p.id ? { ...x, value: nv } : x))
                          );
                        }}
                        className="w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 font-mono text-xs text-cyan-200"
                      />
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}

// ============================================================================
// 3. Godot Engine ConfigFile (.cfg / .ini) & app_userdata Discovery Editor
// ============================================================================
export function GodotEditor({
  savePath,
  gameNameHint,
  gameId,
  onSelectFile,
  onNotify,
  onBackupCreated,
}: {
  savePath: string | null;
  gameNameHint?: string | null;
  gameId?: string | null;
  onSelectFile: (path: string) => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
  onBackupCreated?: () => void;
}) {
  const [projects, setProjects] = useState<GodotProjectSaves[]>([]);
  const [entries, setEntries] = useState<GodotConfigEntry[]>([]);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    api
      .discoverGodotUserdata(gameNameHint ?? null)
      .then(setProjects)
      .catch(() => {});
  }, [gameNameHint]);

  useEffect(() => {
    if (!savePath) {
      setEntries([]);
      return;
    }
    api
      .loadGodotConfig(savePath)
      .then((res) => setEntries(res.entries))
      .catch((e) => onNotify(`Gagal membaca Godot ConfigFile: ${e}`, "err"));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [savePath]);

  const handleSave = async () => {
    if (!savePath) return;
    setSaving(true);
    try {
      await api.saveGodotConfig(savePath, gameId ?? null, entries);
      onNotify("Godot ConfigFile disimpan (Auto-backup dibuat).", "ok");
      onBackupCreated?.();
    } catch (e) {
      onNotify(String(e), "err");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="flex h-full flex-col gap-3 overflow-auto pr-1">
      <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
        <div className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-sky-300">
          <FolderOpen className="h-3.5 w-3.5" /> Godot app_userdata Terdeteksi ({projects.length} project)
        </div>
        {projects.length === 0 ? (
          <p className="mt-1.5 text-xs text-slate-500">
            Tidak ditemukan folder di <code>%APPDATA%\Godot\app_userdata\</code>. Kamu tetap bisa drag &amp; drop file <code>.cfg</code> / <code>.save</code> langsung.
          </p>
        ) : (
          <div className="mt-2 grid grid-cols-1 gap-2 sm:grid-cols-2">
            {projects.slice(0, 8).map((proj) => (
              <div
                key={proj.dir}
                className="rounded border border-slate-800 bg-[#0d1017] p-2 text-xs"
              >
                <div className="font-semibold text-slate-200">{proj.projectName}</div>
                <div className="mt-1 flex flex-wrap gap-1">
                  {proj.files.slice(0, 5).map((f) => (
                    <button
                      key={f.path}
                      onClick={() => onSelectFile(f.path)}
                      className="rounded bg-sky-500/15 px-2 py-0.5 font-mono text-[10px] text-sky-300 hover:bg-sky-500/25"
                    >
                      {f.fileName}
                    </button>
                  ))}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {savePath && (
        <div className="flex flex-1 flex-col rounded-lg border border-slate-800 bg-[#121620] p-3">
          <div className="mb-2 flex items-center justify-between">
            <span className="truncate font-mono text-xs text-slate-400">{savePath}</span>
            <button
              onClick={handleSave}
              disabled={saving}
              className="inline-flex items-center gap-1.5 rounded bg-cyan-500 px-3 py-1 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
            >
              <Save className="h-3.5 w-3.5" /> Backup &amp; Simpan
            </button>
          </div>
          <div className="flex-1 overflow-auto rounded border border-slate-800 bg-[#0b0d12]">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
                <tr>
                  <th className="px-3 py-1.5 w-36">Section</th>
                  <th className="px-3 py-1.5 w-48">Key</th>
                  <th className="px-3 py-1.5">Value (Godot Variant)</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/60 font-mono">
                {entries.map((entry, idx) => (
                  <tr key={`${entry.section}.${entry.key}.${idx}`}>
                    <td className="px-3 py-1.5 text-sky-300">[{entry.section}]</td>
                    <td className="px-3 py-1.5 text-slate-200">{entry.key}</td>
                    <td className="px-3 py-1.5">
                      <input
                        value={entry.value}
                        onChange={(e) => {
                          const nv = e.target.value;
                          setEntries((prev) =>
                            prev.map((x, i) => (i === idx ? { ...x, value: nv } : x))
                          );
                        }}
                        className="w-full rounded border border-slate-700 bg-[#121620] px-2 py-0.5 text-xs text-cyan-200"
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}

// ============================================================================
// 4. Wolf RPG Editor (.sav) Binary Int32 Scanner & Safe Patcher
// ============================================================================
export function WolfRpgEditor({
  savePath,
  gameId,
  onNotify,
  onBackupCreated,
}: CommonProps) {
  const [view, setView] = useState<WolfSaveView | null>(null);
  const [targetVal, setTargetVal] = useState("");
  const [matches, setMatches] = useState<WolfIntMatch[]>([]);
  const [newValMap, setNewValMap] = useState<Record<number, string>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .inspectWolfSave(savePath)
      .then(setView)
      .catch((e) => onNotify(String(e), "err"));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [savePath]);

  const handleScan = async () => {
    const parsed = Number(targetVal);
    if (!targetVal.trim() || Number.isNaN(parsed)) {
      onNotify("Masukkan angka Int32 (misal Gold/HP saat ini) untuk discan.", "err");
      return;
    }
    setBusy(true);
    try {
      const res = await api.scanWolfInt32(savePath, Math.trunc(parsed));
      setMatches(res);
      const initMap: Record<number, string> = {};
      for (const m of res) initMap[m.offset] = String(m.value);
      setNewValMap(initMap);
      onNotify(`Ditemukan ${res.length} offset Int32 bernilai ${parsed}.`, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    } finally {
      setBusy(false);
    }
  };

  const handlePatchSingle = async (offset: number) => {
    const val = Number(newValMap[offset]);
    if (Number.isNaN(val)) {
      onNotify("Nilai baru harus berupa angka bulat.", "err");
      return;
    }
    try {
      await api.patchWolfInt32(savePath, gameId ?? null, [
        { offset, newValue: Math.trunc(val) },
      ]);
      onNotify(
        `Offset 0x${offset.toString(16).toUpperCase()} diubah ke ${val} (Auto-backup dibuat).`,
        "ok"
      );
      onBackupCreated?.();
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  return (
    <div className="flex h-full flex-col gap-3 overflow-auto pr-1">
      {view && (
        <div className="rounded-lg border border-slate-800 bg-[#121620] p-3 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="rounded bg-amber-500/15 px-2 py-0.5 font-mono text-amber-300">
              Wolf RPG Editor (.sav) · {(view.sizeBytes / 1024).toFixed(1)} KB
            </span>
            <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400">
              <ShieldCheck className="h-3.5 w-3.5" /> Auto-Backup Wajib Aktif
            </span>
          </div>
          <div className="mt-2 font-mono text-[10px] text-slate-500">
            Header: {view.headerHex}
          </div>
          {view.isLikelyObfuscated && (
            <div className="mt-2 rounded border border-amber-500/30 bg-amber-950/20 p-2 text-amber-200">
              Save Wolf RPG ini kemungkinan terenkripsi/terkompresi — jika nilai Int32 tidak ditemukan, gunakan tab <strong>Live Cheat &amp; Mem (Universal Memory Scanner)</strong> saat game berjalan!
            </div>
          )}
          {view.extractedStrings.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-1">
              {view.extractedStrings.slice(0, 12).map((s, i) => (
                <span
                  key={i}
                  className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-300"
                >
                  {s}
                </span>
              ))}
            </div>
          )}
        </div>
      )}

      <div className="flex items-center gap-2 rounded-lg border border-slate-800 bg-[#121620] p-3">
        <input
          type="number"
          value={targetVal}
          onChange={(e) => setTargetVal(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && handleScan()}
          placeholder="Cari nilai Int32 di .sav (misal Gold/HP: 1250)"
          className="flex-1 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-xs text-cyan-200"
        />
        <button
          onClick={handleScan}
          disabled={busy}
          className="rounded bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
        >
          Scan Offset .sav
        </button>
      </div>

      <div className="flex-1 overflow-auto rounded-lg border border-slate-800 bg-[#121620]">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
            <tr>
              <th className="px-3 py-1.5">Offset</th>
              <th className="px-3 py-1.5">Nilai Lama</th>
              <th className="px-3 py-1.5 w-48">Nilai Baru</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/60 font-mono">
            {matches.length === 0 && (
              <tr>
                <td colSpan={3} className="px-3 py-6 text-center font-sans text-slate-500">
                  Masukkan angka yang kamu lihat di dalam game (misal Gold) untuk mencari lokasinya di file <code>.sav</code>.
                </td>
              </tr>
            )}
            {matches.map((m) => (
              <tr key={m.offset}>
                <td className="px-3 py-1.5 text-slate-300">{m.offsetHex}</td>
                <td className="px-3 py-1.5 text-slate-400">{m.value}</td>
                <td className="px-3 py-1.5">
                  <div className="flex gap-1.5">
                    <input
                      type="number"
                      value={newValMap[m.offset] ?? ""}
                      onChange={(e) =>
                        setNewValMap((prev) => ({
                          ...prev,
                          [m.offset]: e.target.value,
                        }))
                      }
                      className="w-28 rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 text-xs text-cyan-200"
                    />
                    <button
                      onClick={() => handlePatchSingle(m.offset)}
                      className="rounded bg-emerald-500/20 px-2 py-0.5 font-sans text-[11px] font-semibold text-emerald-300 hover:bg-emerald-500/30"
                    >
                      Patch
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
