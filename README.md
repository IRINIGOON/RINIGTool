# RINIGTool

> **Lightweight, 100% Portable Save Editor, Live Cheat Companion & Game Manager** for PC game engines (non-Visual Novel).  
> Built with **Tauri v2 (Rust + WebView2 + React + TypeScript)** — ~6.5 MB portable executable, ~28 MB idle RAM, zero system clutter.

---

## Key Features

### 1. Multi-Engine Save Editor (with Mandatory Auto-Backup & Quick Stats Auto-Detect)
Every save modification automatically creates a SHA-256 verified backup in `./data/backups/` before writing, with 1-click **Restore** in **Backups & Vault**.

| Engine / Format | Support Level | Capabilities |
| --- | --- | --- |
| **RPG Maker MV & MZ** (`.rpgsave`, `.rmmzsave`) | Visual Editor | Gold, Steps, Party Stats/HP/MP/TP/ParamPlus, Inventory (+ DB catalog names, incl. `bin/package.nw`), Switches, Variables, Quick Cheats & Diff Preview |
| **RPG Maker XP / VX / VX Ace** (`.rxdata`, `.rvdata`, `.rvdata2`) | Visual Editor | Pure-Rust Ruby Marshal 4.8 parser & round-trip verified patcher (Gold, Steps, Actors, Switches, Variables) |
| **Unity (Mono & IL2CPP)** | Save + Mod Helper | Deep recursive `LocalLow` & local save scan, **Quick Stats Auto-Detect** for Easy Save 3 (`.es3`) & Windows Registry `PlayerPrefs` (with JSON snapshot backup), PE arch (`x64`/`x86`) detection, **1-Click BepInEx & UnityExplorer Installer**, and Plugin Toggle Manager |
| **TyranoScript / TyranoBuilder** (`.sav`) | Visual Quick Stats + JSON | Automatic `url_encoded_json` codec (including legacy `%uXXXX` & UTF-16 emoji surrogate pairs) with Quick Stats Auto-Detect & Auto-Backup |
| **Unreal Engine 4 / 5** (`.sav` GVAS) | Property Editor | Offset-aware GVAS binary property parser & patcher (`Int`, `UInt32`, `Int64`, `Float`, `Double`, `Bool`, `Str`, nested structs) |
| **Godot Engine (3.x / 4.x)** | ConfigFile Editor | Auto-discovers `%APPDATA%\Godot\app_userdata\` + visual section/key editor for `.cfg`/`.ini` |
| **Wolf RPG Editor** (`.sav` + `BasicData`) | Offset Scanner + Map | Header inspector, Int32 offset scanner & patcher, plus `Data/BasicData/*.project` variable/database name map |
| **Universal PC Games** | Quick Stats + Inspector | Auto-detects JSON, URL-Encoded JSON, Base64, Gzip, Zlib, Deflate, LZString, plain text, and read-only Hex preview |

### 2. Live Cheat & Memory Engine (Separate Companion Window)
Runs cleanly from RINIGTool's own window — no invasive DirectX/Vulkan overlay hooks.
- **Universal Memory Scanner (Rust Native)**: First/Next Scan (`Int32`, `Int64`, `Float`, `Double`, `Byte`, **`RGSS 2n+1`**, **`XOR Int32`**, UTF-8/UTF-16, AoB `??`), Unknown Initial Value & Between ranges, Engine Smart Scan Presets, 1/2-level Pointer Scanner, Live Pointer-Chain Watchlist Freezer, Undo Write, Global In-Game Hotkeys (`F6`/`F7`/`F8`), Win32 Pause/Slow-Mo (`0x–1x`), and Portable Cheat Tables (`./data/cheat_tables/`).
- **Unity Live Bridge (Mono BepInEx 5 + IL2CPP BepInEx 6)**: Embedded lightweight C# plugins (`RINIGToolUnityBridge.Mono.dll` / `IL2CPP.dll`) providing **Universal Speedhack & Pause (`0x–5x` via `Time.timeScale`)** and **Live Auto-Finder Gold / HP / MP / EXP / Level / Stats** (including `ObscuredInt`/`ObscuredFloat` + Freeze) without manual memory scanning.
- **RPG Maker MV / MZ Local Live Bridge (60 FPS Zero-Stutter)**: Non-destructive dual-injection (`plugins.js` + `index.html` with `.rinigtool.bak` & 1-click uninstall) supporting **God Mode**, **1-Hit Kill**, **Damage Multiplier** (incl. Action-RPG `QJ-MPMZ` Damage Pipeline), **Game Speed (1x–5x)**, **Free Shop**, **Unlimited Items**, **Live Gold/Items/Stats/Switches/Variables**, and on-demand catalog sync.
- **RGSS (XP/VX/Ace) & Wolf RPG Auto-Live Inspector**: `RGSS1/2/3*.dll` module detector, Wolf `Data/BasicData` variable name map, and **1-Click Live Pair Auto-Locator** (`Int32` & `RGSS 2n+1` with `.rvdata2`/`.rvdata`/`.rxdata` save fingerprinting).

### 3. Game Manager & Global Drag-and-Drop (19+ PC Game Engines)
- **Drag & Drop anywhere**: Drop `Game.exe`, `package.nw` / `*.nw`, a game folder, or a save file directly onto the window to auto-detect, launch, and cheat immediately.
- **Recursive Auto-Scan (Depth 4)**: Batch-imports nested game folders with smart engine detection (Unity, RPGM MV/MZ/XP/VX/Ace/2K/2K3, Wolf RPG Pro, RPG Developer Bakin, TyranoScript, Godot, Unreal, GameMaker, NW.js `.nw` unpack/restore, Electron, MonoGame, LÖVE2D, Clickteam, Flash/AIR, Java).
- **Smart Launcher**: **Play + Cheat** 1-click launch, Custom Launch Arguments, and **Locale Emulator (`LEProc.exe`)** support.
- **100% Portable**: All SQLite metadata, backups, and cheat tables live strictly inside `./data/` next to `RINIGTool.exe`.

---

## Security, Anti-Cheat & Plugin Verification

- **Single-Player Offline Use**: RINIGTool uses standard Win32 memory & process APIs (`ReadProcessMemory`, `WriteProcessMemory`, `NtSuspendProcess`/`NtResumeProcess`) designed strictly for **offline single-player games**. Always close RINIGTool before launching online multiplayer games protected by kernel anti-cheat (Vanguard, EAC, BattlEye, etc.).
- **Localhost Hardening & Strict CSP**: Local bridge HTTP servers (`127.0.0.1:41937` & `127.0.0.1:41938`) bind exclusively to loopback and reject public web `Origin` headers with `403 Forbidden`. Tauri's WebView enforces a strict Content Security Policy.
- **Rebuilding the Unity Live Bridge DLLs from Source**: Full C# source code for both embedded BepInEx plugins lives in [`plugins/unity-bridge/Mono/`](plugins/unity-bridge/Mono/RinigUnityBridgeMono.cs) and [`plugins/unity-bridge/IL2CPP/`](plugins/unity-bridge/IL2CPP/RinigUnityBridgeIl2Cpp.cs). You can inspect and recompile them yourself with .NET SDK (`dotnet build -c Release`) and place the outputs in `src-tauri/assets/unity/`.

---

## Development Setup

### Prerequisites
- [Rust](https://rustup.rs/) (Windows GNU/MinGW-w64 or MSVC)
- [Bun](https://bun.sh/) (or Node.js)
- Windows 10/11 (Microsoft Edge WebView2 Runtime — pre-installed on Windows 11)

### Commands
```bash
# Install frontend dependencies
bun install

# Run in development mode
bun run tauri dev

# Run Rust unit tests
cd src-tauri && cargo test

# Build optimized standalone release executable
bun run tauri build --no-bundle
```

For portable distribution, copy `src-tauri/target/release/rinigtool.exe` (renamed to `RINIGTool.exe`) together with `WebView2Loader.dll`.
