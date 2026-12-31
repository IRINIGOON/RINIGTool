import { useEffect, useMemo, useState } from "react";
import {
  Check,
  Coins,
  FileCode2,
  Package,
  Plus,
  RefreshCw,
  Save,
  Search,
  ShieldCheck,
  Sliders,
  Sparkles,
  ToggleLeft,
  Users,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  DiffEntry,
  RpgmActorView,
  RpgmInventoryEntry,
  RpgmSavePatch,
  RpgmSaveView,
  RpgmSwitchEntry,
  RpgmVariableEntry,
} from "../types";

interface Props {
  savePath: string;
  installDir?: string | null;
  gameId?: string | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
  onBackupCreated?: () => void;
}

type TabId = "party" | "inventory" | "switches" | "variables" | "raw";

const STAT_LABELS = ["MHP+", "MMP+", "ATK+", "DEF+", "MAT+", "MDF+", "AGI+", "LUK+"];

export function RpgmEditor({
  savePath,
  installDir,
  gameId,
  onNotify,
  onBackupCreated,
}: Props) {
  const [view, setView] = useState<RpgmSaveView | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<TabId>("party");

  // Editable local state
  const [gold, setGold] = useState(0);
  const [steps, setSteps] = useState(0);
  const [actors, setActors] = useState<RpgmActorView[]>([]);
  const [items, setItems] = useState<RpgmInventoryEntry[]>([]);
  const [weapons, setWeapons] = useState<RpgmInventoryEntry[]>([]);
  const [armors, setArmors] = useState<RpgmInventoryEntry[]>([]);
  const [switches, setSwitches] = useState<RpgmSwitchEntry[]>([]);
  const [variables, setVariables] = useState<RpgmVariableEntry[]>([]);

  // Filters & Inventory adder
  const [search, setSearch] = useState("");
  const [invKind, setInvKind] = useState<"items" | "weapons" | "armors">("items");
  const [addCatalogId, setAddCatalogId] = useState<number>(1);
  const [addCatalogQty, setAddCatalogQty] = useState<number>(10);

  // Diff Preview modal
  const [diffs, setDiffs] = useState<DiffEntry[] | null>(null);
  const [applying, setApplying] = useState(false);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api.loadRpgmSave(savePath, installDir);
      setView(data);
      setGold(data.gold);
      setSteps(data.steps);
      setActors(data.actors.map((a) => ({ ...a, paramPlus: [...a.paramPlus] })));
      setItems(data.items.map((i) => ({ ...i })));
      setWeapons(data.weapons.map((i) => ({ ...i })));
      setArmors(data.armors.map((i) => ({ ...i })));
      setSwitches(data.switches.map((s) => ({ ...s })));
      setVariables(data.variables.map((v) => ({ ...v })));
      if (data.itemCatalog.length > 0) setAddCatalogId(data.itemCatalog[0].id);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [savePath, installDir]);

  const buildPatch = (): RpgmSavePatch => {
    if (!view) {
      return {
        gold: null,
        steps: null,
        actors: [],
        items: [],
        weapons: [],
        armors: [],
        switches: [],
        variables: [],
      };
    }

    const origActorMap = new Map(view.actors.map((a) => [a.id, a]));
    const actorPatches = actors
      .filter((a) => {
        const orig = origActorMap.get(a.id);
        if (!orig) return false;
        return (
          orig.level !== a.level ||
          orig.hp !== a.hp ||
          orig.mp !== a.mp ||
          orig.tp !== a.tp ||
          orig.paramPlus.some((p, i) => p !== a.paramPlus[i])
        );
      })
      .map((a) => ({
        id: a.id,
        level: a.level,
        hp: a.hp,
        mp: a.mp,
        tp: a.tp,
        paramPlus: a.paramPlus,
      }));

    const diffBag = (
      current: RpgmInventoryEntry[],
      original: RpgmInventoryEntry[]
    ) => {
      const origMap = new Map(original.map((e) => [e.id, e.quantity]));
      const out: { id: number; quantity: number }[] = [];
      for (const entry of current) {
        if ((origMap.get(entry.id) ?? 0) !== entry.quantity) {
          out.push({ id: entry.id, quantity: entry.quantity });
        }
      }
      return out;
    };

    const origSwMap = new Map(view.switches.map((s) => [s.id, s.value]));
    const switchPatches = switches
      .filter((s) => origSwMap.get(s.id) !== s.value)
      .map((s) => ({ id: s.id, value: s.value }));

    const origVarMap = new Map(view.variables.map((v) => [v.id, v.value]));
    const variablePatches = variables
      .filter((v) => JSON.stringify(origVarMap.get(v.id)) !== JSON.stringify(v.value))
      .map((v) => ({ id: v.id, value: v.value }));

    return {
      gold: gold !== view.gold ? gold : null,
      steps: steps !== view.steps ? steps : null,
      actors: actorPatches,
      items: diffBag(items, view.items),
      weapons: diffBag(weapons, view.weapons),
      armors: diffBag(armors, view.armors),
      switches: switchPatches,
      variables: variablePatches,
    };
  };

  const handlePreview = async () => {
    try {
      const patch = buildPatch();
      const preview = await api.previewRpgmPatch(savePath, patch);
      if (preview.length === 0) {
        onNotify("Belum ada perubahan yang dilakukan.", "err");
        return;
      }
      setDiffs(preview);
    } catch (e) {
      onNotify(`Gagal membuat preview: ${e}`, "err");
    }
  };

  const handleConfirmApply = async () => {
    setApplying(true);
    try {
      const patch = buildPatch();
      const res = await api.applyRpgmPatch(savePath, gameId ?? null, patch);
      setDiffs(null);
      onNotify(
        `Berhasil menerapkan ${res.diffs.length} perubahan (Auto-backup dibuat).`,
        "ok"
      );
      onBackupCreated?.();
      await load();
    } catch (e) {
      onNotify(`Gagal menyimpan save: ${e}`, "err");
    } finally {
      setApplying(false);
    }
  };

  // Quick Cheat Presets
  const presetRichGold = () => setGold((g) => Math.max(g, 9999999));
  const presetMaxHpMp = () =>
    setActors((prev) =>
      prev.map((a) => ({ ...a, hp: Math.max(a.hp, 9999), mp: Math.max(a.mp, 9999) }))
    );
  const presetBoostStats = () =>
    setActors((prev) =>
      prev.map((a) => ({
        ...a,
        paramPlus: a.paramPlus.map((p) => p + 500),
      }))
    );

  const activeBag =
    invKind === "items" ? items : invKind === "weapons" ? weapons : armors;
  const setActiveBag =
    invKind === "items" ? setItems : invKind === "weapons" ? setWeapons : setArmors;
  const activeCatalog = useMemo(() => {
    if (!view) return [];
    return invKind === "items"
      ? view.itemCatalog
      : invKind === "weapons"
      ? view.weaponCatalog
      : view.armorCatalog;
  }, [view, invKind]);

  const handleAddInventoryItem = () => {
    const foundCatalog = activeCatalog.find((c) => c.id === addCatalogId);
    const label = foundCatalog?.name ?? `${invKind.slice(0, -1)} #${addCatalogId}`;
    setActiveBag((prev) => {
      const exists = prev.find((i) => i.id === addCatalogId);
      if (exists) {
        return prev.map((i) =>
          i.id === addCatalogId ? { ...i, quantity: i.quantity + addCatalogQty } : i
        );
      }
      return [...prev, { id: addCatalogId, name: label, quantity: addCatalogQty }].sort(
        (a, b) => a.id - b.id
      );
    });
  };

  const filteredSwitches = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return switches.slice(0, 200);
    return switches
      .filter((s) => s.name.toLowerCase().includes(q) || String(s.id).includes(q))
      .slice(0, 200);
  }, [switches, search]);

  const filteredVariables = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return variables.slice(0, 200);
    return variables
      .filter((v) => v.name.toLowerCase().includes(q) || String(v.id).includes(q))
      .slice(0, 200);
  }, [variables, search]);

  if (loading) {
    return (
      <div className="flex h-64 items-center justify-center text-sm text-slate-400">
        Mendekode file save RPG Maker...
      </div>
    );
  }

  if (error || !view) {
    return (
      <div className="rounded-lg border border-rose-500/30 bg-rose-950/20 p-4 text-sm text-rose-200">
        <div className="font-medium">Gagal membuka save RPG Maker</div>
        <div className="mt-1 font-mono text-xs text-rose-300/90">{error}</div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col gap-3">
      {/* Top Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-[#121620] px-3 py-2">
        <div className="flex items-center gap-2 text-xs">
          <span className="rounded bg-cyan-500/15 px-2 py-0.5 font-mono text-cyan-300">
            {view.format}
          </span>
          <span className="truncate max-w-md font-mono text-slate-400" title={view.path}>
            {view.path}
          </span>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={load}
            className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/60 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <RefreshCw className="h-3.5 w-3.5" /> Reload
          </button>
          <button
            onClick={handlePreview}
            className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400"
          >
            <Save className="h-3.5 w-3.5" /> Preview &amp; Apply
          </button>
        </div>
      </div>

      {/* Quick Cheat Presets */}
      <div className="flex flex-wrap items-center gap-2 rounded-lg border border-slate-800/80 bg-[#10141d] px-3 py-2">
        <span className="inline-flex items-center gap-1 text-xs font-semibold text-amber-300">
          <Zap className="h-3.5 w-3.5" /> Quick Cheats:
        </span>
        <button
          onClick={presetRichGold}
          className="rounded border border-amber-500/30 bg-amber-500/10 px-2.5 py-1 text-xs text-amber-200 hover:bg-amber-500/20"
        >
          Gold → 9,999,999
        </button>
        <button
          onClick={presetMaxHpMp}
          className="rounded border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-xs text-emerald-200 hover:bg-emerald-500/20"
        >
          Max Party HP/MP (9999)
        </button>
        <button
          onClick={presetBoostStats}
          className="rounded border border-violet-500/30 bg-violet-500/10 px-2.5 py-1 text-xs text-violet-200 hover:bg-violet-500/20"
        >
          <span className="inline-flex items-center gap-1">
            <Sparkles className="h-3 w-3" /> All Stats +500
          </span>
        </button>
        <span className="ml-auto inline-flex items-center gap-1 text-[11px] text-emerald-400/90">
          <ShieldCheck className="h-3.5 w-3.5" /> Auto-Backup Aktif
        </span>
      </div>

      {/* Sub-navigation Tabs */}
      <div className="flex items-center gap-1 border-b border-slate-800 pb-1">
        {(
          [
            { id: "party", label: `Party & Gold (${actors.length})`, icon: Users },
            {
              id: "inventory",
              label: `Inventory (${items.length + weapons.length + armors.length})`,
              icon: Package,
            },
            { id: "switches", label: `Switches (${switches.length})`, icon: ToggleLeft },
            { id: "variables", label: `Variables (${variables.length})`, icon: Sliders },
            { id: "raw", label: "Raw JSON", icon: FileCode2 },
          ] as const
        ).map((t) => {
          const Icon = t.icon;
          const active = tab === t.id;
          return (
            <button
              key={t.id}
              onClick={() => {
                setTab(t.id);
                setSearch("");
              }}
              className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition ${
                active
                  ? "bg-slate-800 text-cyan-300"
                  : "text-slate-400 hover:bg-slate-800/40 hover:text-slate-200"
              }`}
            >
              <Icon className="h-3.5 w-3.5" />
              {t.label}
            </button>
          );
        })}
      </div>

      {/* Tab Content */}
      <div className="flex-1 overflow-auto pr-1">
        {tab === "party" && (
          <div className="space-y-3">
            {/* Gold & Steps */}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
                <label className="flex items-center gap-1.5 text-xs font-medium text-slate-400">
                  <Coins className="h-3.5 w-3.5 text-amber-400" /> Party Gold
                </label>
                <input
                  type="number"
                  value={gold}
                  onChange={(e) => setGold(Number(e.target.value) || 0)}
                  className="mt-1.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-sm text-amber-200 focus:border-cyan-500 focus:outline-none"
                />
              </div>
              <div className="rounded-lg border border-slate-800 bg-[#121620] p-3">
                <label className="text-xs font-medium text-slate-400">Total Steps</label>
                <input
                  type="number"
                  value={steps}
                  onChange={(e) => setSteps(Number(e.target.value) || 0)}
                  className="mt-1.5 w-full rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 font-mono text-sm text-slate-100 focus:border-cyan-500 focus:outline-none"
                />
              </div>
            </div>

            {/* Actors Grid */}
            <div className="space-y-2.5">
              {actors.map((actor, idx) => (
                <div
                  key={actor.id}
                  className="rounded-lg border border-slate-800 bg-[#121620] p-3"
                >
                  <div className="mb-2 flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[11px] text-slate-400">
                        #{actor.id}
                      </span>
                      <span className="text-sm font-semibold text-slate-100">
                        {actor.name}
                      </span>
                      {actor.nickname && (
                        <span className="text-xs text-slate-500">({actor.nickname})</span>
                      )}
                    </div>
                  </div>

                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    {(
                      [
                        ["Level", "level"],
                        ["HP", "hp"],
                        ["MP", "mp"],
                        ["TP", "tp"],
                      ] as const
                    ).map(([label, key]) => (
                      <div key={key}>
                        <label className="text-[11px] text-slate-400">{label}</label>
                        <input
                          type="number"
                          value={actor[key]}
                          onChange={(e) => {
                            const val = Number(e.target.value) || 0;
                            setActors((prev) =>
                              prev.map((a, i) => (i === idx ? { ...a, [key]: val } : a))
                            );
                          }}
                          className="mt-0.5 w-full rounded border border-slate-700/80 bg-[#0b0d12] px-2 py-1 font-mono text-xs text-slate-100 focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                    ))}
                  </div>

                  <div className="mt-2.5 grid grid-cols-4 gap-2 sm:grid-cols-8">
                    {STAT_LABELS.map((statLabel, sIdx) => (
                      <div key={statLabel}>
                        <label className="text-[10px] font-mono text-slate-500">
                          {statLabel}
                        </label>
                        <input
                          type="number"
                          value={actor.paramPlus[sIdx] ?? 0}
                          onChange={(e) => {
                            const val = Number(e.target.value) || 0;
                            setActors((prev) =>
                              prev.map((a, i) => {
                                if (i !== idx) return a;
                                const next = [...a.paramPlus];
                                next[sIdx] = val;
                                return { ...a, paramPlus: next };
                              })
                            );
                          }}
                          className="mt-0.5 w-full rounded border border-slate-800 bg-[#0b0d12] px-1.5 py-1 font-mono text-xs text-cyan-200 focus:border-cyan-500 focus:outline-none"
                        />
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {tab === "inventory" && (
          <div className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex gap-1">
                {(["items", "weapons", "armors"] as const).map((k) => (
                  <button
                    key={k}
                    onClick={() => {
                      setInvKind(k);
                      const cat =
                        k === "items"
                          ? view.itemCatalog
                          : k === "weapons"
                          ? view.weaponCatalog
                          : view.armorCatalog;
                      if (cat.length > 0) setAddCatalogId(cat[0].id);
                    }}
                    className={`rounded px-2.5 py-1 text-xs capitalize ${
                      invKind === k
                        ? "bg-cyan-500/20 text-cyan-300"
                        : "bg-slate-800/50 text-slate-400 hover:text-slate-200"
                    }`}
                  >
                    {k}
                  </button>
                ))}
              </div>

              {/* Add Item Bar */}
              <div className="flex items-center gap-1.5">
                {activeCatalog.length > 0 ? (
                  <select
                    value={addCatalogId}
                    onChange={(e) => setAddCatalogId(Number(e.target.value))}
                    className="max-w-[220px] rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 text-xs text-slate-200"
                  >
                    {activeCatalog.map((c) => (
                      <option key={c.id} value={c.id}>
                        #{c.id} — {c.name}
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    type="number"
                    min={1}
                    value={addCatalogId}
                    onChange={(e) => setAddCatalogId(Number(e.target.value) || 1)}
                    placeholder="ID"
                    className="w-20 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-xs"
                  />
                )}
                <input
                  type="number"
                  min={1}
                  value={addCatalogQty}
                  onChange={(e) => setAddCatalogQty(Number(e.target.value) || 1)}
                  className="w-16 rounded border border-slate-700 bg-[#0b0d12] px-2 py-1 font-mono text-xs"
                />
                <button
                  onClick={handleAddInventoryItem}
                  className="inline-flex items-center gap-1 rounded bg-slate-700 px-2.5 py-1 text-xs text-slate-100 hover:bg-slate-600"
                >
                  <Plus className="h-3.5 w-3.5" /> Tambah
                </button>
              </div>
            </div>

            <div className="overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
                  <tr>
                    <th className="px-3 py-2 w-16">ID</th>
                    <th className="px-3 py-2">Nama</th>
                    <th className="px-3 py-2 w-32">Jumlah</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/60">
                  {activeBag.length === 0 && (
                    <tr>
                      <td colSpan={3} className="px-3 py-6 text-center text-slate-500">
                        Kosong. Gunakan tombol Tambah di atas untuk memasukkan item.
                      </td>
                    </tr>
                  )}
                  {activeBag.map((entry) => (
                    <tr key={entry.id} className="hover:bg-slate-800/30">
                      <td className="px-3 py-1.5 font-mono text-slate-500">#{entry.id}</td>
                      <td className="px-3 py-1.5 text-slate-200">{entry.name}</td>
                      <td className="px-3 py-1.5">
                        <input
                          type="number"
                          min={0}
                          value={entry.quantity}
                          onChange={(e) => {
                            const qty = Math.max(0, Number(e.target.value) || 0);
                            setActiveBag((prev) =>
                              prev.map((x) =>
                                x.id === entry.id ? { ...x, quantity: qty } : x
                              )
                            );
                          }}
                          className="w-24 rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 font-mono text-xs text-cyan-200"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {tab === "switches" && (
          <div className="space-y-2">
            <div className="relative">
              <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Cari Switch berdasarkan ID atau nama..."
                className="w-full rounded-md border border-slate-800 bg-[#121620] py-1.5 pl-8 pr-3 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
              />
            </div>
            <div className="overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
                  <tr>
                    <th className="px-3 py-2 w-20">ID</th>
                    <th className="px-3 py-2">Nama Switch</th>
                    <th className="px-3 py-2 w-28">Status</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/60">
                  {filteredSwitches.map((sw) => (
                    <tr key={sw.id} className="hover:bg-slate-800/30">
                      <td className="px-3 py-1.5 font-mono text-slate-500">
                        #{String(sw.id).padStart(4, "0")}
                      </td>
                      <td className="px-3 py-1.5 text-slate-200">{sw.name}</td>
                      <td className="px-3 py-1.5">
                        <button
                          onClick={() =>
                            setSwitches((prev) =>
                              prev.map((s) =>
                                s.id === sw.id ? { ...s, value: !s.value } : s
                              )
                            )
                          }
                          className={`rounded px-2.5 py-0.5 font-mono text-[11px] font-semibold ${
                            sw.value
                              ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40"
                              : "bg-slate-800 text-slate-400 border border-slate-700"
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
          </div>
        )}

        {tab === "variables" && (
          <div className="space-y-2">
            <div className="relative">
              <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Cari Variable berdasarkan ID atau nama..."
                className="w-full rounded-md border border-slate-800 bg-[#121620] py-1.5 pl-8 pr-3 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
              />
            </div>
            <div className="overflow-hidden rounded-lg border border-slate-800 bg-[#121620]">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-slate-800 bg-[#0e121a] text-slate-400">
                  <tr>
                    <th className="px-3 py-2 w-20">ID</th>
                    <th className="px-3 py-2">Nama Variable</th>
                    <th className="px-3 py-2 w-48">Nilai</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/60">
                  {filteredVariables.map((v) => (
                    <tr key={v.id} className="hover:bg-slate-800/30">
                      <td className="px-3 py-1.5 font-mono text-slate-500">
                        #{String(v.id).padStart(4, "0")}
                      </td>
                      <td className="px-3 py-1.5 text-slate-200">{v.name}</td>
                      <td className="px-3 py-1.5">
                        <input
                          value={
                            typeof v.value === "string"
                              ? v.value
                              : JSON.stringify(v.value)
                          }
                          onChange={(e) => {
                            const raw = e.target.value;
                            let parsed: unknown = raw;
                            if (raw !== "" && !Number.isNaN(Number(raw))) {
                              parsed = Number(raw);
                            }
                            setVariables((prev) =>
                              prev.map((x) =>
                                x.id === v.id ? { ...x, value: parsed } : x
                              )
                            );
                          }}
                          className="w-full rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 font-mono text-xs text-cyan-200"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        )}

        {tab === "raw" && (
          <pre className="max-h-[540px] overflow-auto rounded-lg border border-slate-800 bg-[#0d1017] p-3 font-mono text-[11px] text-slate-300">
            {JSON.stringify(view.rawJson, null, 2)}
          </pre>
        )}
      </div>

      {/* Diff Preview Confirmation Modal */}
      {diffs && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-xs">
          <div className="w-full max-w-lg rounded-xl border border-slate-700 bg-[#121620] p-4 shadow-2xl">
            <h3 className="text-sm font-semibold text-slate-100">
              Konfirmasi Perubahan Save ({diffs.length} field)
            </h3>
            <p className="mt-1 text-xs text-slate-400">
              Backup otomatis akan disimpan ke folder portable sebelum file asli ditulis.
            </p>
            <div className="mt-3 max-h-64 overflow-auto rounded-lg border border-slate-800 bg-[#0b0d12]">
              <table className="w-full text-left text-xs">
                <thead className="border-b border-slate-800 text-slate-400">
                  <tr>
                    <th className="px-3 py-1.5">Field</th>
                    <th className="px-3 py-1.5">Sebelum</th>
                    <th className="px-3 py-1.5">Sesudah</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-800/70 font-mono">
                  {diffs.map((d, i) => (
                    <tr key={i}>
                      <td className="px-3 py-1.5 font-sans text-slate-200">{d.field}</td>
                      <td className="px-3 py-1.5 text-rose-300">{d.before}</td>
                      <td className="px-3 py-1.5 text-emerald-300">{d.after}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                onClick={() => setDiffs(null)}
                disabled={applying}
                className="rounded-md border border-slate-700 px-3 py-1.5 text-xs text-slate-300 hover:bg-slate-800"
              >
                Batal
              </button>
              <button
                onClick={handleConfirmApply}
                disabled={applying}
                className="inline-flex items-center gap-1.5 rounded-md bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-emerald-400 disabled:opacity-50"
              >
                <Check className="h-3.5 w-3.5" />
                {applying ? "Menyimpan..." : "Backup & Terapkan"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
