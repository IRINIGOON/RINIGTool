import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  Coins,
  Download,
  HeartPulse,
  Package,
  Play,
  Radio,
  RefreshCw,
  RotateCcw,
  Shield,
  Skull,
  Sliders,
  Sparkles,
  Swords,
  ToggleLeft,
  Zap,
} from "lucide-react";
import { api } from "../api";
import type {
  BridgeInstallStatus,
  GameRecord,
  RpgmBridgeCheats,
  RpgmBridgeStatus,
} from "../types";

interface Props {
  games: GameRecord[];
  selectedGame: GameRecord | null;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function RpgmBridgeView({ games, selectedGame, onNotify }: Props) {
  // ============================================================================
  // 2. RPG Maker MV / MZ Local Live Cheat Bridge State
  // ============================================================================
  const rpgmGames = useMemo(
    () =>
      games.filter(
        (g) => g.engine === "RPG Maker MV" || g.engine === "RPG Maker MZ"
      ),
    [games]
  );

  const [bridgeGameId, setBridgeGameId] = useState<string>("");
  const [bridgeInstall, setBridgeInstall] = useState<BridgeInstallStatus | null>(
    null
  );
  const [bridgeStatus, setBridgeStatus] = useState<RpgmBridgeStatus | null>(null);
  const [liveGoldInput, setLiveGoldInput] = useState("999999");
  const [liveSearch, setLiveSearch] = useState("");
  const [liveDataTab, setLiveDataTab] = useState<
    "items" | "party" | "switches" | "variables"
  >("items");
  const [liveBagKind, setLiveBagKind] = useState<"item" | "weapon" | "armor">(
    "item"
  );
  const [ownedOnly, setOwnedOnly] = useState(false);
  const [editingVar, setEditingVar] = useState<{
    id: number;
    value: string;
  } | null>(null);

  // Sync RPGM Bridge dropdown when a new RPGM MV/MZ game is selected or dropped
  useEffect(() => {
    if (
      selectedGame &&
      (selectedGame.engine === "RPG Maker MV" ||
        selectedGame.engine === "RPG Maker MZ")
    ) {
      setBridgeGameId(selectedGame.id);
    }
  }, [selectedGame]);

  const activeRpgmGame = useMemo(() => {
    if (bridgeGameId) {
      return rpgmGames.find((g) => g.id === bridgeGameId) ?? null;
    }
    if (
      selectedGame &&
      (selectedGame.engine === "RPG Maker MV" ||
        selectedGame.engine === "RPG Maker MZ")
    ) {
      return selectedGame;
    }
    return rpgmGames[0] ?? null;
  }, [bridgeGameId, rpgmGames, selectedGame]);

  const filteredBag = useMemo(() => {
    if (!bridgeStatus) return [];
    const rawBag =
      liveBagKind === "item"
        ? bridgeStatus.telemetry.items
        : liveBagKind === "weapon"
        ? bridgeStatus.telemetry.weapons
        : bridgeStatus.telemetry.armors;
    const q = liveSearch.trim().toLowerCase();
    return rawBag
      .filter((it) => {
        if (ownedOnly && it.count <= 0) return false;
        if (!q) return true;
        return it.name.toLowerCase().includes(q) || String(it.id).includes(q);
      })
      .slice(0, 150);
  }, [bridgeStatus, liveBagKind, ownedOnly, liveSearch]);

  useEffect(() => {
    if (activeRpgmGame) {
      api
        .rpgmBridgeCheckInstall(activeRpgmGame.installDir)
        .then(setBridgeInstall)
        .catch(() => setBridgeInstall(null));
    } else {
      setBridgeInstall(null);
    }
  }, [activeRpgmGame]);

  // Adaptive bridge polling: 550ms when connected, 1500ms when idle/disconnected
  const isBridgeConnected = bridgeStatus?.telemetry.connected ?? false;
  useEffect(() => {
    
    let alive = true;
    const poll = async () => {
      try {
        const st = await api.rpgmBridgeStatus();
        if (alive) setBridgeStatus(st);
      } catch {
        // ignore
      }
    };
    poll();
    const timer = window.setInterval(poll, isBridgeConnected ? 550 : 1500);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [isBridgeConnected]);

  const updateBridgeCheats = async (patch: Partial<RpgmBridgeCheats>) => {
    if (!bridgeStatus) return;
    const next: RpgmBridgeCheats = { ...bridgeStatus.cheats, ...patch };
    try {
      const updated = await api.rpgmBridgeSetCheats(next);
      setBridgeStatus((prev) => (prev ? { ...prev, cheats: updated } : prev));
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const sendBridgeAction = async (
    kind: string,
    value?: unknown,
    id?: number,
    toastLabel?: string,
    extra?: string
  ) => {
    if (!bridgeStatus?.telemetry.connected) {
      onNotify(
        "Game belum terhubung ke Live Bridge! Klik 'Pasang Bridge & Main' dulu agar plugin terbaru aktif.",
        "err"
      );
      return;
    }
    try {
      await api.rpgmBridgePushAction({ kind, value, id, extra });
      if (toastLabel) onNotify(toastLabel, "ok");
    } catch (e) {
      onNotify(String(e), "err");
    }
  };

  const handleInstallAndLaunchRpgm = async (launchAfter: boolean) => {
    if (!activeRpgmGame) return;
    try {
      if (launchAfter && activeRpgmGame.exePath) {
        const res = await api.launchGameSmart(activeRpgmGame.id, true);
        const st = await api.rpgmBridgeCheckInstall(activeRpgmGame.installDir);
        setBridgeInstall(st);
        onNotify(res.message, "ok");
      } else {
        const st = await api.rpgmBridgeInstall(activeRpgmGame.installDir);
        setBridgeInstall(st);
        onNotify("Plugin RINIGToolBridge.js terpasang (plugins.js asli dibackup).", "ok");
      }
    } catch (e) {
      onNotify(`Gagal pasang bridge: ${e}`, "err");
    }
  };

  const handleUninstallRpgmBridge = async () => {
    if (!activeRpgmGame) return;
    try {
      const st = await api.rpgmBridgeUninstall(activeRpgmGame.installDir);
      setBridgeInstall(st);
      onNotify("Bridge dihapus — plugins.js asli dipulihkan 100%.", "ok");
    } catch (e) {
      onNotify(`Gagal hapus bridge: ${e}`, "err");
    }
  };

  return (
        <div className="flex flex-1 flex-col gap-3 overflow-auto pr-1">
          {/* Game Selector + Non-Destructive Plugin Injector */}
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-800 bg-[#121620] p-3">
            <div className="flex flex-wrap items-center gap-2">
              <select
                value={activeRpgmGame?.id ?? ""}
                onChange={(e) => setBridgeGameId(e.target.value)}
                className="max-w-xs rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1.5 text-xs text-slate-200"
              >
                {rpgmGames.length === 0 && (
                  <option value="">
                    Belum ada game RPG Maker MV/MZ (Drag &amp; Drop Game.exe!)
                  </option>
                )}
                {rpgmGames.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name} ({g.engine})
                  </option>
                ))}
              </select>

              {activeRpgmGame && (
                <>
                  <button
                    onClick={() => handleInstallAndLaunchRpgm(true)}
                    className="inline-flex items-center gap-1.5 rounded-md bg-violet-500 px-3 py-1.5 text-xs font-semibold text-white hover:bg-violet-400"
                  >
                    <Play className="h-3.5 w-3.5" /> Pasang Bridge &amp; Main
                  </button>
                  {!bridgeInstall?.installed ? (
                    <button
                      onClick={() => handleInstallAndLaunchRpgm(false)}
                      className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
                    >
                      <Download className="h-3.5 w-3.5" /> Pasang Plugin Saja
                    </button>
                  ) : (
                    <button
                      onClick={handleUninstallRpgmBridge}
                      className="inline-flex items-center gap-1 rounded-md border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-xs text-rose-200 hover:bg-rose-500/20"
                    >
                      <RotateCcw className="h-3.5 w-3.5" /> Bersihkan / Restore plugins.js
                    </button>
                  )}
                </>
              )}
            </div>

            {/* Live Heartbeat Status */}
            <div className="flex flex-wrap items-center gap-2 text-xs">
              {bridgeStatus?.telemetry.connected &&
                bridgeStatus.telemetry.lastActionMsg && (
                  <span
                    className={`max-w-xs truncate rounded border px-2 py-0.5 font-mono text-[10px] ${
                      bridgeStatus.telemetry.lastActionMsg.startsWith("ERR")
                        ? "border-rose-500/40 bg-rose-500/15 text-rose-200"
                        : "border-cyan-500/35 bg-cyan-500/10 text-cyan-200"
                    }`}
                    title={bridgeStatus.telemetry.lastActionMsg}
                  >
                    {bridgeStatus.telemetry.lastActionMsg}
                  </span>
                )}
              <span
                className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 font-medium ${
                  bridgeStatus?.telemetry.connected
                    ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                    : "border-slate-700 bg-slate-800/70 text-slate-400"
                }`}
              >
                <Radio
                  className={`h-3 w-3 ${
                    bridgeStatus?.telemetry.connected ? "animate-pulse" : ""
                  }`}
                />
                {bridgeStatus?.telemetry.connected
                  ? `Terhubung: ${bridgeStatus.telemetry.gameTitle}${
                      bridgeStatus.telemetry.sceneName
                        ? ` · ${bridgeStatus.telemetry.sceneName}`
                        : ""
                    }`
                  : `Menunggu game di port 127.0.0.1:${bridgeStatus?.serverPort ?? 41937}`}
              </span>
            </div>
          </div>

          {bridgeStatus?.telemetry.connected &&
            bridgeStatus.telemetry.inTitleOrLoading && (
              <div className="rounded-lg border border-amber-500/40 bg-amber-950/30 px-3 py-2 text-xs text-amber-200">
                Game masih berada di <strong>{bridgeStatus.telemetry.sceneName || "Title Screen"}</strong>. Masuk ke{" "}
                <strong>New Game / Load Save</strong> dulu agar perubahan Gold, Item, &amp; Stats tidak tertimpa saat memuat save!
              </div>
            )}

          {/* Live Cheat Toggles Grid */}
          {bridgeStatus && (
            <div className="grid grid-cols-1 gap-3 lg:grid-cols-12">
              {/* Persistent Cheat Toggles */}
              <div className="space-y-3 rounded-lg border border-slate-800 bg-[#121620] p-3.5 lg:col-span-7">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  Live Cheat Toggles (Real-Time)
                </h3>

                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {(
                    [
                      {
                        key: "godMode",
                        label: "God Mode",
                        desc: "Party kebal HP",
                        icon: Shield,
                      },
                      {
                        key: "oneHitKill",
                        label: "1-Hit Kill",
                        desc: "Musuh langsung K.O",
                        icon: Swords,
                      },
                      {
                        key: "freeShop",
                        label: "Free Shop",
                        desc: "Harga toko 0 Gold",
                        icon: Coins,
                      },
                      {
                        key: "unlimitedItems",
                        label: "Unlimited Items",
                        desc: "Item tidak berkurang",
                        icon: Sparkles,
                      },
                    ] as const
                  ).map((item) => {
                    const Icon = item.icon;
                    const on = bridgeStatus.cheats[item.key];
                    return (
                      <button
                        key={item.key}
                        onClick={() => updateBridgeCheats({ [item.key]: !on })}
                        className={`flex flex-col items-start rounded-lg border p-2.5 text-left transition ${
                          on
                            ? "border-cyan-500/50 bg-cyan-500/15 text-cyan-100"
                            : "border-slate-800 bg-[#0d1017] text-slate-400 hover:border-slate-700"
                        }`}
                      >
                        <div className="flex w-full items-center justify-between">
                          <Icon className="h-4 w-4" />
                          <span
                            className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-bold ${
                              on
                                ? "bg-cyan-400 text-slate-950"
                                : "bg-slate-800 text-slate-500"
                            }`}
                          >
                            {on ? "ON" : "OFF"}
                          </span>
                        </div>
                        <div className="mt-2 text-xs font-semibold">{item.label}</div>
                        <div className="text-[10px] opacity-70">{item.desc}</div>
                      </button>
                    );
                  })}
                </div>

                {/* Speed & Damage Multipliers */}
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <div className="rounded-lg border border-slate-800 bg-[#0d1017] p-2.5">
                    <div className="text-[11px] font-medium text-slate-400">
                      Game Speed Multiplier
                    </div>
                    <div className="mt-1.5 flex gap-1">
                      {[1, 2, 3, 5].map((spd) => (
                        <button
                          key={spd}
                          onClick={() => updateBridgeCheats({ speedMultiplier: spd })}
                          className={`flex-1 rounded py-1 font-mono text-xs font-semibold ${
                            bridgeStatus.cheats.speedMultiplier === spd
                              ? "bg-amber-400 text-slate-950"
                              : "bg-slate-800 text-slate-300 hover:bg-slate-700"
                          }`}
                        >
                          {spd}x
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="rounded-lg border border-slate-800 bg-[#0d1017] p-2.5">
                    <div className="text-[11px] font-medium text-slate-400">
                      Damage Multiplier
                    </div>
                    <div className="mt-1.5 flex gap-1">
                      {[1, 2, 5, 10].map((dmg) => (
                        <button
                          key={dmg}
                          onClick={() => updateBridgeCheats({ damageMultiplier: dmg })}
                          className={`flex-1 rounded py-1 font-mono text-xs font-semibold ${
                            bridgeStatus.cheats.damageMultiplier === dmg
                              ? "bg-rose-400 text-slate-950"
                              : "bg-slate-800 text-slate-300 hover:bg-slate-700"
                          }`}
                        >
                          {dmg}x
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              </div>

              {/* Instant Live Actions */}
              <div className="space-y-3 rounded-lg border border-slate-800 bg-[#121620] p-3.5 lg:col-span-5">
                <h3 className="text-xs font-semibold uppercase tracking-wider text-slate-300">
                  Instant Actions (Live)
                </h3>

                <div className="rounded-lg border border-slate-800 bg-[#0d1017] p-2.5">
                  <div className="flex items-center justify-between text-[11px] text-slate-400">
                    <span>Live Gold</span>
                    <span className="font-mono text-amber-300">
                      Sekarang: {bridgeStatus.telemetry.gold.toLocaleString()} G
                    </span>
                  </div>
                  <div className="mt-1.5 flex gap-1.5">
                    <input
                      type="number"
                      value={liveGoldInput}
                      onChange={(e) => setLiveGoldInput(e.target.value)}
                      className="flex-1 rounded border border-slate-700 bg-[#121620] px-2 py-1 font-mono text-xs text-amber-200"
                    />
                    <button
                      onClick={() =>
                        sendBridgeAction(
                          "setGold",
                          Number(liveGoldInput) || 0,
                          undefined,
                          `Gold diatur ke ${liveGoldInput}`
                        )
                      }
                      className="rounded bg-amber-500/20 px-2.5 py-1 text-xs font-semibold text-amber-200 hover:bg-amber-500/30"
                    >
                      Set
                    </button>
                    <button
                      onClick={() =>
                        sendBridgeAction("addGold", 100000, undefined, "+100,000 Gold dikirim")
                      }
                      className="rounded bg-slate-800 px-2 py-1 font-mono text-xs text-slate-200 hover:bg-slate-700"
                    >
                      +100k
                    </button>
                  </div>
                </div>

                <div className="grid grid-cols-3 gap-1.5">
                  <button
                    onClick={() =>
                      sendBridgeAction("fullHeal", null, undefined, "Full Heal Party dikirim!")
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-emerald-500/30 bg-emerald-500/10 py-2 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/20"
                  >
                    <HeartPulse className="h-3.5 w-3.5" /> Full Heal
                  </button>
                  <button
                    onClick={() =>
                      sendBridgeAction(
                        "clearStates",
                        null,
                        undefined,
                        "Semua status/debuff party dibersihkan!"
                      )
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-sky-500/30 bg-sky-500/10 py-2 text-[11px] font-medium text-sky-200 hover:bg-sky-500/20"
                  >
                    <Sparkles className="h-3.5 w-3.5" /> Clear Status
                  </button>
                  <button
                    onClick={() =>
                      sendBridgeAction(
                        "setEnemyHp",
                        1,
                        undefined,
                        "HP semua musuh diubah menjadi 1!"
                      )
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-amber-500/30 bg-amber-500/10 py-2 text-[11px] font-medium text-amber-200 hover:bg-amber-500/20"
                    title="Ubah HP semua musuh yang hidup di battle menjadi 1"
                  >
                    <Swords className="h-3.5 w-3.5" /> Enemy HP=1
                    {bridgeStatus.telemetry.inBattle && (
                      <span className="font-mono text-[9px] text-amber-300">
                        ({bridgeStatus.telemetry.aliveEnemies} musuh)
                      </span>
                    )}
                  </button>
                  <button
                    onClick={() =>
                      sendBridgeAction(
                        "setEnemyHp",
                        0,
                        undefined,
                        "Instant Kill semua musuh di battle!"
                      )
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-rose-500/30 bg-rose-500/10 py-2 text-[11px] font-medium text-rose-200 hover:bg-rose-500/20"
                  >
                    <Skull className="h-3.5 w-3.5" /> Enemy HP=0
                  </button>
                  <button
                    onClick={() =>
                      sendBridgeAction("levelUpParty", 1, undefined, "Party Level +1 dikirim!")
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-cyan-500/30 bg-cyan-500/10 py-2 text-[11px] font-medium text-cyan-200 hover:bg-cyan-500/20"
                  >
                    <Zap className="h-3.5 w-3.5" /> Level +1
                  </button>
                  <button
                    onClick={() =>
                      sendBridgeAction("levelUpParty", 10, undefined, "Party Level +10 dikirim!")
                    }
                    className="inline-flex flex-col items-center gap-1 rounded-lg border border-violet-500/30 bg-violet-500/10 py-2 text-[11px] font-medium text-violet-200 hover:bg-violet-500/20"
                  >
                    <Sparkles className="h-3.5 w-3.5" /> Level +10
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* Live Items, Party Stats/EXP, Switches & Variables Inspector */}
          {bridgeStatus && (
            <div className="flex flex-1 flex-col rounded-lg border border-slate-800 bg-[#121620] p-3">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 pb-2">
                <div className="flex flex-wrap gap-1 text-xs">
                  {(
                    [
                      [
                        "items",
                        `Live Items (${
                          bridgeStatus.telemetry.items.length +
                          bridgeStatus.telemetry.weapons.length +
                          bridgeStatus.telemetry.armors.length
                        })`,
                        Package,
                      ],
                      [
                        "party",
                        `Party Stats & EXP (${bridgeStatus.telemetry.party.length})`,
                        Activity,
                      ],
                      [
                        "switches",
                        `Switches (${bridgeStatus.telemetry.switches.length})`,
                        ToggleLeft,
                      ],
                      [
                        "variables",
                        `Variables (${bridgeStatus.telemetry.variables.length})`,
                        Sliders,
                      ],
                    ] as const
                  ).map(([id, label, Icon]) => (
                    <button
                      key={id}
                      onClick={() => {
                        setLiveDataTab(id);
                        setLiveSearch("");
                      }}
                      className={`inline-flex items-center gap-1.5 rounded px-2.5 py-1 font-medium ${
                        liveDataTab === id
                          ? "bg-slate-800 text-cyan-300"
                          : "text-slate-400 hover:text-slate-200"
                      }`}
                    >
                      <Icon className="h-3.5 w-3.5" /> {label}
                    </button>
                  ))}
                </div>

                {liveDataTab !== "party" && (
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() =>
                        sendBridgeAction(
                          "refreshCatalog",
                          null,
                          undefined,
                          "Menyinkronkan katalog item & switch/variabel..."
                        )
                      }
                      className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-1 text-[11px] text-cyan-300 hover:bg-slate-700"
                      title="Refresh katalog item, switch, dan variabel dari game (on-demand agar 60 FPS mulus)"
                    >
                      <RefreshCw className="h-3 w-3" /> Sync
                    </button>
                    <input
                      value={liveSearch}
                      onChange={(e) => setLiveSearch(e.target.value)}
                      placeholder="Cari ID / nama..."
                      className="w-52 rounded border border-slate-700 bg-[#0b0d12] px-2.5 py-1 text-xs text-slate-200"
                    />
                  </div>
                )}
              </div>

              <div className="mt-2 max-h-80 overflow-auto">
                {/* LIVE ITEMS / WEAPONS / ARMORS */}
                {liveDataTab === "items" && (
                  <div className="space-y-2">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex gap-1 text-xs">
                        {(
                          [
                            ["item", `Items (${bridgeStatus.telemetry.items.length})`],
                            ["weapon", `Weapons (${bridgeStatus.telemetry.weapons.length})`],
                            ["armor", `Armors (${bridgeStatus.telemetry.armors.length})`],
                          ] as const
                        ).map(([k, lbl]) => (
                          <button
                            key={k}
                            onClick={() => setLiveBagKind(k)}
                            className={`rounded px-2.5 py-1 text-[11px] font-medium ${
                              liveBagKind === k
                                ? "bg-cyan-500/20 text-cyan-300"
                                : "bg-slate-800/60 text-slate-400 hover:text-slate-200"
                            }`}
                          >
                            {lbl}
                          </button>
                        ))}
                      </div>
                      <label className="flex cursor-pointer items-center gap-1.5 text-[11px] text-slate-400">
                        <input
                          type="checkbox"
                          checked={ownedOnly}
                          onChange={(e) => setOwnedOnly(e.target.checked)}
                          className="h-3.5 w-3.5 accent-cyan-500"
                        />
                        Hanya yang dimiliki
                      </label>
                    </div>

                    {filteredBag.length === 0 ? (
                      <div className="py-6 text-center text-xs text-slate-500">
                        {bridgeStatus.telemetry.connected
                          ? "Tidak ada item yang cocok dengan filter."
                          : "Drag & Drop Game.exe RPG Maker MV/MZ (atau klik Pasang Bridge & Main) untuk mengedit Item/Weapon/Armor secara live!"}
                      </div>
                    ) : (
                      <table className="w-full text-left text-xs">
                        <thead className="sticky top-0 bg-[#0e121a] text-slate-400">
                          <tr>
                            <th className="px-2 py-1.5 w-14">ID</th>
                            <th className="px-2 py-1.5">Nama</th>
                            <th className="px-2 py-1.5 w-20">Dimiliki</th>
                            <th className="px-2 py-1.5 w-48 text-right">Tambah / Ubah Live</th>
                          </tr>
                        </thead>
                        <tbody className="divide-y divide-slate-800/60">
                          {filteredBag.map((it) => (
                            <tr key={it.id} className="hover:bg-slate-800/30">
                              <td className="px-2 py-1.5 font-mono text-slate-500">
                                #{it.id}
                              </td>
                              <td className="px-2 py-1.5 text-slate-200">{it.name}</td>
                              <td className="px-2 py-1.5 font-mono text-cyan-300">
                                {it.count}
                              </td>
                              <td className="px-2 py-1.5 text-right">
                                <div className="inline-flex items-center gap-1">
                                  {[1, 10, 99].map((amt) => (
                                    <button
                                      key={amt}
                                      onClick={() =>
                                        sendBridgeAction(
                                          "addItem",
                                          amt,
                                          it.id,
                                          `+${amt} ${it.name} ditambahkan!`,
                                          liveBagKind
                                        )
                                      }
                                      className="rounded bg-cyan-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/30"
                                    >
                                      +{amt}
                                    </button>
                                  ))}
                                  {it.count > 0 && (
                                    <button
                                      onClick={() =>
                                        sendBridgeAction(
                                          "setItem",
                                          0,
                                          it.id,
                                          `${it.name} diatur ke 0`,
                                          liveBagKind
                                        )
                                      }
                                      className="rounded bg-rose-500/15 px-1.5 py-0.5 font-mono text-[10px] text-rose-300 hover:bg-rose-500/25"
                                    >
                                      0
                                    </button>
                                  )}
                                </div>
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                )}

                {/* LIVE PARTY STATS & EXP EDITOR */}
                {liveDataTab === "party" && (
                  <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
                    {bridgeStatus.telemetry.party.length === 0 && (
                      <div className="col-span-full py-6 text-center text-xs text-slate-500">
                        Jalankan game RPG Maker MV/MZ dengan Bridge terpasang untuk melihat &amp; mengedit stats party real-time.
                      </div>
                    )}
                    {bridgeStatus.telemetry.party.map((a) => (
                      <div
                        key={a.id}
                        className="rounded-lg border border-slate-800 bg-[#0d1017] p-3 text-xs"
                      >
                        <div className="flex items-center justify-between">
                          <div className="flex items-center gap-2">
                            <span className="font-semibold text-slate-100">{a.name}</span>
                            {a.stateCount > 0 && (
                              <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] text-amber-300">
                                {a.stateCount} status
                              </span>
                            )}
                          </div>
                          <span className="font-mono text-cyan-300">
                            Lv.{a.level} · EXP {a.exp.toLocaleString()}
                          </span>
                        </div>

                        <div className="mt-1.5 flex gap-3 font-mono text-[11px]">
                          <span className="text-emerald-300">
                            HP: {a.hp}/{a.mhp}
                          </span>
                          <span className="text-sky-300">
                            MP: {a.mp}/{a.mmp}
                          </span>
                        </div>

                        <div className="mt-1.5 grid grid-cols-6 gap-1 rounded bg-[#121620] p-1.5 text-center font-mono text-[10px]">
                          <div>
                            <div className="text-slate-500">ATK</div>
                            <div className="text-slate-200">{a.atk}</div>
                          </div>
                          <div>
                            <div className="text-slate-500">DEF</div>
                            <div className="text-slate-200">{a.def}</div>
                          </div>
                          <div>
                            <div className="text-slate-500">MAT</div>
                            <div className="text-slate-200">{a.mat}</div>
                          </div>
                          <div>
                            <div className="text-slate-500">MDF</div>
                            <div className="text-slate-200">{a.mdf}</div>
                          </div>
                          <div>
                            <div className="text-slate-500">AGI</div>
                            <div className="text-slate-200">{a.agi}</div>
                          </div>
                          <div>
                            <div className="text-slate-500">LUK</div>
                            <div className="text-slate-200">{a.luk}</div>
                          </div>
                        </div>

                        <div className="mt-2 flex flex-wrap gap-1">
                          <button
                            onClick={() =>
                              sendBridgeAction(
                                "setActorStat",
                                1000,
                                a.id,
                                `${a.name} +1,000 EXP!`,
                                "addExp"
                              )
                            }
                            className="rounded bg-cyan-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/25"
                          >
                            +1k EXP
                          </button>
                          <button
                            onClick={() =>
                              sendBridgeAction(
                                "setActorStat",
                                10000,
                                a.id,
                                `${a.name} +10,000 EXP!`,
                                "addExp"
                              )
                            }
                            className="rounded bg-cyan-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-cyan-200 hover:bg-cyan-500/25"
                          >
                            +10k EXP
                          </button>
                          <button
                            onClick={() =>
                              sendBridgeAction(
                                "setActorStat",
                                100,
                                a.id,
                                `${a.name} All Stats +100!`,
                                "boostParams"
                              )
                            }
                            className="rounded bg-violet-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-violet-200 hover:bg-violet-500/25"
                          >
                            Stats +100
                          </button>
                          <button
                            onClick={() =>
                              sendBridgeAction(
                                "setActorStat",
                                500,
                                a.id,
                                `${a.name} All Stats +500!`,
                                "boostParams"
                              )
                            }
                            className="rounded bg-violet-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-violet-200 hover:bg-violet-500/25"
                          >
                            Stats +500
                          </button>
                          <button
                            onClick={() =>
                              sendBridgeAction(
                                "setActorStat",
                                99,
                                a.id,
                                `${a.name} diatur ke Level 99!`,
                                "level"
                              )
                            }
                            className="rounded bg-amber-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-amber-200 hover:bg-amber-500/25"
                          >
                            Lv.99
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}

                {liveDataTab === "switches" && (
                  <table className="w-full text-left text-xs">
                    <tbody className="divide-y divide-slate-800/60">
                      {bridgeStatus.telemetry.switches
                        .filter(
                          (s) =>
                            !liveSearch.trim() ||
                            s.name.toLowerCase().includes(liveSearch.toLowerCase()) ||
                            String(s.id).includes(liveSearch)
                        )
                        .map((sw) => (
                          <tr key={sw.id}>
                            <td className="py-1.5 pr-3 font-mono text-slate-500 w-16">
                              #{sw.id}
                            </td>
                            <td className="py-1.5 text-slate-200">{sw.name}</td>
                            <td className="py-1.5 text-right">
                              <button
                                onClick={() =>
                                  sendBridgeAction("setSwitch", !sw.value, sw.id)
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
                )}

                {liveDataTab === "variables" && (
                  <table className="w-full text-left text-xs">
                    <tbody className="divide-y divide-slate-800/60">
                      {bridgeStatus.telemetry.variables
                        .filter(
                          (v) =>
                            !liveSearch.trim() ||
                            v.name.toLowerCase().includes(liveSearch.toLowerCase()) ||
                            String(v.id).includes(liveSearch)
                        )
                        .map((vr) => (
                          <tr key={vr.id}>
                            <td className="py-1.5 pr-3 font-mono text-slate-500 w-16">
                              #{vr.id}
                            </td>
                            <td className="py-1.5 text-slate-200">{vr.name}</td>
                            <td className="py-1.5 text-right w-40">
                              <input
                                value={
                                  editingVar?.id === vr.id
                                    ? editingVar.value
                                    : String(vr.value ?? 0)
                                }
                                onFocus={() =>
                                  setEditingVar({
                                    id: vr.id,
                                    value: String(vr.value ?? 0),
                                  })
                                }
                                onChange={(e) =>
                                  setEditingVar({
                                    id: vr.id,
                                    value: e.target.value,
                                  })
                                }
                                onBlur={() => {
                                  if (editingVar?.id === vr.id) {
                                    const raw = editingVar.value;
                                    setEditingVar(null);
                                    if (raw !== String(vr.value ?? 0)) {
                                      const val =
                                        raw !== "" && !Number.isNaN(Number(raw))
                                          ? Number(raw)
                                          : raw;
                                      sendBridgeAction("setVariable", val, vr.id);
                                    }
                                  }
                                }}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    (e.target as HTMLInputElement).blur();
                                  }
                                }}
                                className="w-32 rounded border border-slate-700 bg-[#0b0d12] px-2 py-0.5 font-mono text-xs text-cyan-200"
                              />
                            </td>
                          </tr>
                        ))}
                    </tbody>
                  </table>
                )}
              </div>
            </div>
          )}
        </div>
  );
}
