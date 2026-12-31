import { useEffect, useState } from "react";
import { Box, Cpu, Sparkles, Zap } from "lucide-react";
import { ClassicLiveView } from "./ClassicLiveView";
import { MemoryScannerView } from "./MemoryScannerView";
import { RpgmBridgeView } from "./RpgmBridgeView";
import { UnityBridgeView } from "./UnityBridgeView";
import type { GameRecord } from "../types";

export type LiveCheatSubTab = "memory" | "unity" | "rpgm" | "classic";

interface Props {
  games: GameRecord[];
  selectedGame: GameRecord | null;
  initialTab?: LiveCheatSubTab;
  autoAttachTarget?: { pid: number; name: string } | null;
  autoFilterProcessName?: string | null;
  onAutoAttachHandled?: () => void;
  onAutoFilterHandled?: () => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function LiveCheatsPanel({
  games,
  selectedGame,
  initialTab = "memory",
  autoAttachTarget = null,
  autoFilterProcessName = null,
  onAutoAttachHandled,
  onAutoFilterHandled,
  onNotify,
}: Props) {
  const [subTab, setSubTab] = useState<LiveCheatSubTab>(initialTab);

  useEffect(() => {
    setSubTab(initialTab);
  }, [initialTab]);

  return (
    <div className="flex h-full flex-col gap-3 overflow-hidden p-4">
      {/* Header & Sub-tab Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-2.5">
        <div>
          <h1 className="text-base font-semibold text-slate-100">
            Live Cheat &amp; Memory Engine
          </h1>
          <p className="text-xs text-slate-400">
            Berjalan dari jendela terpisah RINIGTool — stabil tanpa bentrok dengan render game.
          </p>
        </div>

        <div className="flex flex-wrap rounded-lg border border-slate-800 bg-[#0e1118] p-1 text-xs">
          <button
            onClick={() => setSubTab("memory")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 font-medium transition ${
              subTab === "memory"
                ? "bg-cyan-500/20 text-cyan-300"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            <Cpu className="h-3.5 w-3.5" /> Memory Scanner
          </button>
          <button
            onClick={() => setSubTab("unity")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 font-medium transition ${
              subTab === "unity"
                ? "bg-emerald-500/20 text-emerald-300"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            <Box className="h-3.5 w-3.5" /> Unity Live Bridge
          </button>
          <button
            onClick={() => setSubTab("rpgm")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 font-medium transition ${
              subTab === "rpgm"
                ? "bg-violet-500/20 text-violet-300"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            <Zap className="h-3.5 w-3.5" /> RPGM MV/MZ Bridge
          </button>
          <button
            onClick={() => setSubTab("classic")}
            className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 font-medium transition ${
              subTab === "classic"
                ? "bg-amber-500/20 text-amber-300"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            <Sparkles className="h-3.5 w-3.5" /> RGSS &amp; Wolf Live
          </button>
        </div>
      </div>

      {subTab === "memory" && (
        <MemoryScannerView
          selectedGame={selectedGame}
          autoAttachTarget={autoAttachTarget}
          autoFilterProcessName={autoFilterProcessName}
          onAutoAttachHandled={onAutoAttachHandled}
          onAutoFilterHandled={onAutoFilterHandled}
          onNotify={onNotify}
        />
      )}
      {subTab === "unity" && (
        <UnityBridgeView
          games={games}
          selectedGame={selectedGame}
          onNotify={onNotify}
        />
      )}
      {subTab === "rpgm" && (
        <RpgmBridgeView
          games={games}
          selectedGame={selectedGame}
          onNotify={onNotify}
        />
      )}
      {subTab === "classic" && (
        <ClassicLiveView
          games={games}
          selectedGame={selectedGame}
          onNotify={onNotify}
        />
      )}
    </div>
  );
}
