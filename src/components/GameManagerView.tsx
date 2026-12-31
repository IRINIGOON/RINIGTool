import { useMemo, useState } from "react";
import {
  FolderOpen,
  FolderPlus,
  Gamepad2,
  Globe,
  Play,
  Radar,
  RefreshCw,
  Search,
  Settings2,
  Star,
  Tag,
  Trash2,
  Wrench,
  Zap,
} from "lucide-react";
import type { GameRecord, LocaleEmulatorStatus } from "../types";

interface Props {
  games: GameRecord[];
  leStatus: LocaleEmulatorStatus | null;
  scanning: boolean;
  engineBadgeColor: (engine: string) => string;
  onAddSingleGame: () => void;
  onScanRootFolder: () => void;
  onBrowseLeProc: () => void;
  onToggleFavorite: (game: GameRecord) => void;
  onAddTag: (game: GameRecord) => void;
  onLaunchGame: (game: GameRecord, withCheat: boolean) => void;
  onOpenEditor: (game: GameRecord) => void;
  onRedetectGame: (game: GameRecord) => void;
  onOpenLaunchSettings: (game: GameRecord) => void;
  onOpenInExplorer: (dir: string) => void;
  onDeleteGame: (game: GameRecord) => void;
}

function formatLastPlayed(iso: string | null): string | null {
  if (!iso) return null;
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleDateString("id-ID", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function GameManagerView({
  games,
  leStatus,
  scanning,
  engineBadgeColor,
  onAddSingleGame,
  onScanRootFolder,
  onBrowseLeProc,
  onToggleFavorite,
  onAddTag,
  onLaunchGame,
  onOpenEditor,
  onRedetectGame,
  onOpenLaunchSettings,
  onOpenInExplorer,
  onDeleteGame,
}: Props) {
  const [libSearch, setLibSearch] = useState("");
  const [engineFilter, setEngineFilter] = useState("ALL");
  const [tagFilter, setTagFilter] = useState("ALL");
  const [sortBy, setSortBy] = useState<"default" | "name" | "engine" | "recent">(
    "default"
  );

  const allEngines = useMemo(
    () => Array.from(new Set(games.map((g) => g.engine))).sort(),
    [games]
  );

  const allTags = useMemo(
    () => Array.from(new Set(games.flatMap((g) => g.tags))).sort(),
    [games]
  );

  const filteredGames = useMemo(() => {
    const q = libSearch.trim().toLowerCase();
    const list = games.filter((g) => {
      if (engineFilter !== "ALL" && g.engine !== engineFilter) return false;
      if (tagFilter !== "ALL" && !g.tags.includes(tagFilter)) return false;
      if (!q) return true;
      return (
        g.name.toLowerCase().includes(q) ||
        g.engine.toLowerCase().includes(q) ||
        g.engineDetail.toLowerCase().includes(q) ||
        g.tags.some((t) => t.toLowerCase().includes(q))
      );
    });
    const sorted = [...list];
    if (sortBy === "name") {
      sorted.sort((a, b) => a.name.localeCompare(b.name));
    } else if (sortBy === "engine") {
      sorted.sort(
        (a, b) => a.engine.localeCompare(b.engine) || a.name.localeCompare(b.name)
      );
    } else if (sortBy === "recent") {
      sorted.sort((a, b) =>
        (b.lastPlayed ?? "").localeCompare(a.lastPlayed ?? "")
      );
    }
    return sorted;
  }, [games, libSearch, engineFilter, tagFilter, sortBy]);

  return (
    <div className="flex h-full flex-col gap-4 overflow-hidden p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="text-base font-semibold text-slate-100">
            Game Manager ({filteredGames.length})
          </h1>
          <p className="text-xs text-slate-400">
            Drag &amp; drop <code>Game.exe</code> atau folder game kapan saja untuk deteksi otomatis engine.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            onClick={onAddSingleGame}
            className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/80 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <FolderPlus className="h-3.5 w-3.5" /> Tambah 1 Game
          </button>
          <button
            onClick={onScanRootFolder}
            disabled={scanning}
            className="inline-flex items-center gap-1.5 rounded-md bg-cyan-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-cyan-400 disabled:opacity-50"
          >
            <Radar className="h-3.5 w-3.5" />
            {scanning ? "Scanning..." : "Auto-Scan Folder Game"}
          </button>
        </div>
      </div>

      {/* Locale Emulator Status Bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-800 bg-[#10141d] px-3 py-2 text-xs">
        <div className="flex min-w-0 items-center gap-2">
          <Globe
            className={`h-3.5 w-3.5 shrink-0 ${
              leStatus?.detectedPath ? "text-emerald-400" : "text-slate-500"
            }`}
          />
          <span className="font-medium text-slate-300">Locale Emulator:</span>
          {leStatus?.detectedPath ? (
            <span
              className="truncate font-mono text-[11px] text-emerald-300/90"
              title={leStatus.detectedPath}
            >
              {leStatus.detectedPath} ({leStatus.source === "auto" ? "Auto-Detect" : "Custom"})
            </span>
          ) : (
            <span className="text-slate-500">
              Belum ditemukan (opsional untuk game JP/CN)
            </span>
          )}
        </div>
        <button
          onClick={onBrowseLeProc}
          className="shrink-0 rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
        >
          Pilih LEProc.exe
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative min-w-[200px] flex-1">
          <Search className="absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
          <input
            value={libSearch}
            onChange={(e) => setLibSearch(e.target.value)}
            placeholder="Cari nama game, engine, atau tag..."
            className="w-full rounded-md border border-slate-800 bg-[#121620] py-1.5 pl-8 pr-3 text-xs text-slate-200 focus:border-cyan-500 focus:outline-none"
          />
        </div>
        <select
          value={engineFilter}
          onChange={(e) => setEngineFilter(e.target.value)}
          className="rounded-md border border-slate-800 bg-[#121620] px-2.5 py-1.5 text-xs text-slate-200"
        >
          <option value="ALL">Semua Engine</option>
          {allEngines.map((eng) => (
            <option key={eng} value={eng}>
              {eng}
            </option>
          ))}
        </select>
        <select
          value={tagFilter}
          onChange={(e) => setTagFilter(e.target.value)}
          className="rounded-md border border-slate-800 bg-[#121620] px-2.5 py-1.5 text-xs text-slate-200"
        >
          <option value="ALL">Semua Tag</option>
          {allTags.map((t) => (
            <option key={t} value={t}>
              #{t}
            </option>
          ))}
        </select>
        <select
          value={sortBy}
          onChange={(e) =>
            setSortBy(
              e.target.value as "default" | "name" | "engine" | "recent"
            )
          }
          className="rounded-md border border-slate-800 bg-[#121620] px-2.5 py-1.5 text-xs text-slate-200"
          title="Urutkan library game"
        >
          <option value="default">Urut: Favorit &amp; Terbaru</option>
          <option value="name">Urut: Nama (A–Z)</option>
          <option value="engine">Urut: Game Engine</option>
          <option value="recent">Urut: Terakhir Dimainkan</option>
        </select>
      </div>

      <div className="flex-1 overflow-auto pr-1">
        {filteredGames.length === 0 ? (
          <div className="flex h-64 flex-col items-center justify-center rounded-xl border border-dashed border-slate-800 text-center">
            <Gamepad2 className="h-8 w-8 text-slate-600" />
            <p className="mt-2 text-sm text-slate-400">
              Library game masih kosong.
            </p>
            <p className="mt-1 text-xs text-slate-500">
              Drag &amp; drop <code>Game.exe</code> langsung ke sini atau klik{" "}
              <strong>Auto-Scan Folder Game</strong>.
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {filteredGames.map((g) => (
              <div
                key={g.id}
                className="flex flex-col justify-between rounded-xl border border-slate-800 bg-[#121620] p-3.5 transition hover:border-slate-700"
              >
                <div>
                  <div className="flex items-start justify-between gap-2">
                    <h3
                      className="truncate text-sm font-semibold text-slate-100"
                      title={g.name}
                    >
                      {g.name}
                    </h3>
                    <button
                      onClick={() => onToggleFavorite(g)}
                      className={`shrink-0 rounded p-1 ${
                        g.favorite
                          ? "text-amber-400"
                          : "text-slate-600 hover:text-slate-400"
                      }`}
                      title="Favorit"
                    >
                      <Star
                        className="h-4 w-4"
                        fill={g.favorite ? "currentColor" : "none"}
                      />
                    </button>
                  </div>

                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                    <span
                      className={`rounded border px-2 py-0.5 text-[10px] font-medium ${engineBadgeColor(
                        g.engine
                      )}`}
                    >
                      {g.engine}
                    </span>
                    {g.engineDetail.toLowerCase().includes(".nw") && (
                      <span
                        className="rounded border border-teal-500/35 bg-teal-500/15 px-1.5 py-0.5 font-mono text-[10px] text-teal-200"
                        title={g.engineDetail}
                      >
                        .NW
                      </span>
                    )}
                    {g.useLocaleEmulator && (
                      <span
                        className="rounded border border-emerald-500/30 bg-emerald-500/15 px-1.5 py-0.5 font-mono text-[10px] text-emerald-300"
                        title="Dijalankan via Locale Emulator"
                      >
                        LE
                      </span>
                    )}
                    {g.launchArgs.trim() && (
                      <span
                        className="rounded border border-slate-700 bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-300"
                        title={`Args: ${g.launchArgs}`}
                      >
                        ARGS
                      </span>
                    )}
                    {g.tags.map((t) => (
                      <span
                        key={t}
                        className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-300"
                      >
                        #{t}
                      </span>
                    ))}
                    <button
                      onClick={() => onAddTag(g)}
                      className="inline-flex items-center gap-0.5 rounded bg-slate-800/60 px-1.5 py-0.5 text-[10px] text-slate-500 hover:text-slate-200"
                    >
                      <Tag className="h-2.5 w-2.5" /> +Tag
                    </button>
                  </div>

                  <p
                    className="mt-2 truncate font-mono text-[10px] text-slate-500"
                    title={g.installDir}
                  >
                    {g.installDir}
                  </p>
                  {formatLastPlayed(g.lastPlayed) && (
                    <div className="mt-1 text-[10px] text-slate-500">
                      Terakhir dimainkan:{" "}
                      <span className="text-slate-400">
                        {formatLastPlayed(g.lastPlayed)}
                      </span>
                    </div>
                  )}
                </div>

                <div className="mt-3.5 flex flex-wrap items-center justify-between gap-1.5 border-t border-slate-800/80 pt-2.5">
                  <div className="flex flex-wrap items-center gap-1.5">
                    {g.exePath && (
                      <button
                        onClick={() => onLaunchGame(g, true)}
                        className="inline-flex items-center gap-1 rounded-md bg-violet-500/20 px-2.5 py-1 text-xs font-semibold text-violet-200 hover:bg-violet-500/30"
                        title="Jalankan game + siapkan Live Cheat"
                      >
                        <Zap className="h-3 w-3" /> Play + Cheat
                      </button>
                    )}
                    {g.exePath && (
                      <button
                        onClick={() => onLaunchGame(g, false)}
                        className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800/70 px-2 py-1 text-xs text-slate-200 hover:bg-slate-800"
                        title="Jalankan game normal"
                      >
                        <Play className="h-3 w-3" /> Play
                      </button>
                    )}
                    <button
                      onClick={() => onOpenEditor(g)}
                      className="inline-flex items-center gap-1 rounded-md bg-cyan-500/15 px-2 py-1 text-xs font-medium text-cyan-300 hover:bg-cyan-500/25"
                    >
                      <Wrench className="h-3 w-3" /> Save
                    </button>
                  </div>
                  <div className="flex items-center gap-1">
                    <button
                      onClick={() => onRedetectGame(g)}
                      className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-emerald-300"
                      title="Deteksi ulang engine & folder save game ini"
                    >
                      <RefreshCw className="h-3.5 w-3.5" />
                    </button>
                    <button
                      onClick={() => onOpenLaunchSettings(g)}
                      className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-cyan-300"
                      title="Launch Settings (Args & Locale Emulator)"
                    >
                      <Settings2 className="h-3.5 w-3.5" />
                    </button>
                    <button
                      onClick={() => onOpenInExplorer(g.installDir)}
                      className="rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-amber-300"
                      title="Buka Folder Game di Explorer"
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                    </button>
                    <button
                      onClick={() => onDeleteGame(g)}
                      className="rounded p-1 text-slate-600 hover:bg-rose-500/15 hover:text-rose-300"
                      title="Hapus dari Library"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
