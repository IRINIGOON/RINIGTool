# Changelog — RINIGTool

Semua perubahan penting pada **RINIGTool** dicatat di file ini mengikuti [Semantic Versioning](https://semver.org/) agar setiap rilis mudah dilacak dan di-**rollback** kapan saja.

## Cara Rollback Versi
1. **Rollback Aplikasi Portable (Paling Cepat)**:
   - Buka halaman [GitHub Releases](https://github.com/IRINIGOON/RINIGTool/releases), unduh `RINIGTool-vX.Y.Z-win64-portable.zip` versi yang diinginkan, lalu ganti `RINIGTool.exe` & `WebView2Loader.dll` (folder `data\` tetap aman).
2. **Rollback Source Code (Git)**:
   ```bash
   git fetch --tags
   git checkout v1.00.1
   ```

---

## [v1.00.1] — 2026-12-31 (Public Release · SemVer `1.0.1`)
### Initial Public Release
Rilis publik pertama **RINIGTool Portable** — ringan (~6.5 MB exe, ~28 MB idle RAM), 100% portable, tanpa installer & tanpa ketergantungan runtime developer:

- **Multi-Engine Save Editor (dengan Auto-Backup Wajib & Quick Stats Auto-Detect)**:
  - **RPG Maker MV & MZ** (`.rpgsave`, `.rmmzsave`, termasuk dukungan `www/`, `bin/www/`, dan `bin/package.nw`).
  - **RPG Maker XP / VX / VX Ace** (`.rxdata`, `.rvdata`, `.rvdata2` — pure-Rust Ruby Marshal 4.8 parser & patcher).
  - **Unity (Mono & IL2CPP)**: Deep recursive `LocalLow` & local save scan, **Quick Stats Auto-Detect** untuk **Easy Save 3 (`.es3`)** dan Windows Registry **`PlayerPrefs`**, serta **1-Klik BepInEx & UnityExplorer Installer** + Plugin Toggle Manager.
  - **TyranoScript / TyranoBuilder** (`.sav` — codec `url_encoded_json` termasuk `%uXXXX` & UTF-16 emoji surrogate pairs).
  - **Unreal Engine 4/5** (`.sav` GVAS), **Godot Engine** (`.cfg`/`.ini`), **Wolf RPG Editor** (`.sav` + `Data/BasicData` variable map), dan **Universal Save Inspector** (JSON, Base64, Gzip, Zlib, Deflate, LZString, plain text, Hex preview).
- **Live Cheat & Memory Engine (Jendela Terpisah — Tanpa Overlay Hook)**:
  - **Universal Memory Scanner (Rust Native)**: `Int32`, `Int64`, `Float`, `Double`, `Byte`, **`RGSS 2n+1`**, **`XOR Int32`** (Unity `ObscuredInt`), UTF-8/UTF-16, AoB `??`, Unknown Initial Value, Between range, 1/2-level Pointer Scanner, Live Pointer-Chain Watchlist Freezer, Undo Write, Global Hotkeys (`F6`/`F7`/`F8`), Win32 Pause/Slow-Mo (`0x–1x`), dan Portable Cheat Tables.
  - **Unity Live Bridge (Mono BepInEx 5 + IL2CPP BepInEx 6)**: Plugin C# ter-embed offline (`RINIGToolUnityBridge.Mono.dll` & `IL2CPP.dll`, source lengkap di `plugins/unity-bridge/`), **Universal Speedhack/Pause (`0x–5x`)**, dan **Live Auto-Finder Gold / HP / MP / EXP / Level / Stats** (termasuk `ObscuredInt`/`ObscuredFloat` + Freeze).
  - **RPG Maker MV/MZ Local Live Bridge (60 FPS Zero-Stutter)**: Dual-injection non-destruktif (`plugins.js` + `index.html` dengan backup `.rinigtool.bak` & fallback uninstall aman), antrean aksi Sequence-ID + ACK, dukungan `YEP_ItemCore`, hook Action-RPG `QJ-MPMZ` Damage Pipeline, heartbeat ringan `<1 KB`, & `Sync` on-demand.
  - **RGSS (XP/VX/Ace) & Wolf RPG Auto-Live Inspector**: Deteksi modul `RGSS1/2/3*.dll`, peta variabel `Data/BasicData`, dan **1-Klik Live Pair Auto-Locator** (`Int32` & `RGSS 2n+1`).
- **Game Manager & Global Drag-and-Drop (19+ PC Game Engines)**:
  - Auto-Scan folder rekursif (kedalaman 4) dengan deteksi otomatis Unity, RPG Maker MV/MZ/XP/VX/Ace/2K/2K3, Wolf RPG Pro, RPG Developer Bakin (smart-attach `bakinplayer.exe`), TyranoScript, Godot, Unreal, GameMaker, NW.js `.nw` (unpack/restore dengan backup), Electron, MonoGame, LÖVE2D, Clickteam, Flash/AIR, Java.
  - Smart Launcher (**Play + Cheat**), Custom Launch Arguments, dan dukungan **Locale Emulator (`LEProc.exe`)**.
- **Keamanan & Kualitas**:
  - Filter `Origin` ketat pada HTTP Bridge lokal (`127.0.0.1:41937` & `41938`, menolak origin web publik dengan `403 Forbidden`), Tauri CSP ketat, serta **25 / 25 unit test Rust lulus**.
