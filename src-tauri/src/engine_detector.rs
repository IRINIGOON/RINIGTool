use crate::nw_package::{self, NwPackageInfo};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileCandidate {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub format_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityInfo {
    pub backend: String, // "Mono" | "IL2CPP" | "Unknown"
    pub company_name: Option<String>,
    pub product_name: Option<String>,
    pub data_dir: Option<String>,
    pub bepinex_installed: bool,
    pub locallow_save_dir: Option<String>,
    pub registry_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedEngine {
    pub name: String,
    pub install_dir: String,
    pub exe_path: Option<String>,
    pub engine: String,
    pub engine_detail: String,
    pub save_dir: Option<String>,
    pub save_files: Vec<SaveFileCandidate>,
    pub unity_info: Option<UnityInfo>,
    pub nw_info: Option<NwPackageInfo>,
}

pub fn detect_game_in_dir(dir: &Path) -> Result<DetectedEngine, String> {
    if !dir.exists() || !dir.is_dir() {
        return Err(format!("Folder tidak ditemukan: {}", dir.display()));
    }

    let raw_folder_name = dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown Game".to_string());
    let folder_name = if matches!(
        raw_folder_name.to_lowercase().as_str(),
        "bin" | "www" | "game" | "win64" | "win32" | "windows"
    ) {
        dir.parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(raw_folder_name)
    } else {
        raw_folder_name
    };

    let exe_path = find_primary_exe(dir);
    let nw_info = nw_package::inspect_nw_in_dir(dir)
        .or_else(|| nw_package::inspect_nw_in_dir(&dir.join("bin")));

    // 1. RPG Maker MZ (supports root js/, www/js/, bin/js/, bin/www/js/)
    if let Some((base, layout_label)) = find_rpgm_base_dir(dir, "rmmz_core.js") {
        let save_dir = existing_dir_or_none(base.join("save"))
            .or_else(|| existing_dir_or_none(dir.join("save")))
            .or_else(|| existing_dir_or_none(dir.join("www").join("save")));
        let save_files = save_dir
            .as_ref()
            .map(|sd| collect_save_files(sd, &["rmmzsave"]))
            .unwrap_or_default();
        return Ok(DetectedEngine {
            name: read_rpgm_title(base.join("data").join("System.json")).unwrap_or(folder_name),
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker MZ".to_string(),
            engine_detail: if nw_info.is_some() {
                format!("NW.js / JS ({layout_label}, unpacked .nw, .rmmzsave)")
            } else {
                format!("NW.js / JS ({layout_label}, pako deflate .rmmzsave)")
            },
            save_dir: save_dir.map(|p| p.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info,
        });
    }

    // 2. RPG Maker MV (supports www/js/, root js/, bin/www/js/, bin/js/)
    if let Some((base, layout_label)) = find_rpgm_base_dir(dir, "rpg_core.js") {
        let save_dir = existing_dir_or_none(base.join("save"))
            .or_else(|| existing_dir_or_none(dir.join("save")))
            .or_else(|| existing_dir_or_none(dir.join("www").join("save")));
        let save_files = save_dir
            .as_ref()
            .map(|sd| collect_save_files(sd, &["rpgsave"]))
            .unwrap_or_default();
        return Ok(DetectedEngine {
            name: read_rpgm_title(base.join("data").join("System.json")).unwrap_or(folder_name),
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker MV".to_string(),
            engine_detail: if nw_info.is_some() {
                format!("NW.js / JS ({layout_label}, unpacked .nw, .rpgsave)")
            } else {
                format!("NW.js / JS ({layout_label}, LZString .rpgsave)")
            },
            save_dir: save_dir.map(|p| p.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info,
        });
    }

    // 2b. Packed `.nw` Archive (RPG Maker MV/MZ inside package.nw, Construct 2/3, or general NW.js)
    if let Some(ref nw) = nw_info {
        let local_save = existing_dir_or_none(dir.join("save"))
            .or_else(|| existing_dir_or_none(dir.join("www").join("save")));
        let mut save_files = Vec::new();
        if let Some(ref sd) = local_save {
            save_files.extend(collect_save_files(
                sd,
                &["rpgsave", "rmmzsave", "json", "sav", "save"],
            ));
        }
        if let Some(ref ud) = nw.user_data_dir {
            save_files.extend(collect_save_files_recursive(
                Path::new(ud),
                &["rpgsave", "rmmzsave", "json", "sav", "save", "ldb"],
                2,
            ));
        }
        let save_dir = local_save
            .map(|p| p.to_string_lossy().to_string())
            .or_else(|| nw.user_data_dir.clone());
        let name = nw.title.clone().unwrap_or(folder_name);
        let (engine, detail) = match nw.kind.as_str() {
            "rpgm_mz" => (
                "RPG Maker MZ".to_string(),
                format!("NW.js (.nw packed · {} file)", nw.entry_count),
            ),
            "rpgm_mv" => (
                "RPG Maker MV".to_string(),
                format!("NW.js (.nw packed · {} file)", nw.entry_count),
            ),
            "construct" => (
                "NW.js / Construct".to_string(),
                format!("Construct 2/3 HTML5 (.nw · {} file)", nw.entry_count),
            ),
            _ => (
                "NW.js / HTML5".to_string(),
                format!("NW.js Archive (.nw · {} file)", nw.entry_count),
            ),
        };
        return Ok(DetectedEngine {
            name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine,
            engine_detail: detail,
            save_dir,
            save_files,
            unity_info: None,
            nw_info,
        });
    }

    // 3. Unity (Mono or IL2CPP)
    if let Some(unity) = detect_unity(dir) {
        let mut save_files = Vec::new();
        if let Some(ref ll) = unity.locallow_save_dir {
            save_files.extend(collect_save_files_recursive(
                Path::new(ll),
                &["json", "es3", "sav", "xml", "dat", "txt", "save", "bin", "db"],
                3,
            ));
        }
        // Also check local save directories inside install_dir (recursive depth 3)
        let local_save_dirs = [
            dir.join("Save"),
            dir.join("Saves"),
            dir.join("save"),
            dir.join("saves"),
            dir.join("SaveData"),
            dir.join("savedata"),
            dir.join("UserData"),
            dir.join("Data").join("Save"),
            dir.join("data").join("savedata"),
        ];
        let mut seen_paths = std::collections::HashSet::new();
        for sf in &save_files {
            seen_paths.insert(sf.path.to_lowercase());
        }
        for p in local_save_dirs {
            if p.is_dir() {
                for sf in collect_save_files_recursive(
                    &p,
                    &["json", "es3", "sav", "xml", "dat", "txt", "save", "bin", "db"],
                    3,
                ) {
                    if seen_paths.insert(sf.path.to_lowercase()) {
                        save_files.push(sf);
                    }
                }
            }
        }
        save_files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
        let detail = format!(
            "Unity ({}){}",
            unity.backend,
            if unity.bepinex_installed {
                " · BepInEx terpasang"
            } else {
                ""
            }
        );
        let display_name = unity
            .product_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(folder_name);

        return Ok(DetectedEngine {
            name: display_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: format!("Unity ({})", unity.backend),
            engine_detail: detail,
            save_dir: unity.locallow_save_dir.clone(),
            save_files,
            unity_info: Some(unity),
            nw_info: None,
        });
    }

    // 4. RPG Maker VX Ace / VX / XP
    if dir.join("Game.rgss3a").exists() || has_ext_in(dir, "rvdata2") {
        let save_files = collect_save_files(dir, &["rvdata2"]);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker VX Ace".to_string(),
            engine_detail: "RGSS3 (Ruby Marshal .rvdata2)".to_string(),
            save_dir: Some(dir.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }
    if dir.join("Game.rgss2a").exists() || has_ext_in(dir, "rvdata") {
        let save_files = collect_save_files(dir, &["rvdata"]);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker VX".to_string(),
            engine_detail: "RGSS2 (Ruby Marshal .rvdata)".to_string(),
            save_dir: Some(dir.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }
    if dir.join("Game.rgssad").exists() || has_ext_in(dir, "rxdata") {
        let save_files = collect_save_files(dir, &["rxdata"]);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker XP".to_string(),
            engine_detail: "RGSS (Ruby Marshal .rxdata)".to_string(),
            save_dir: Some(dir.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 5. RPG Maker 2000 / 2003
    if dir.join("RPG_RT.exe").exists() || dir.join("RPG_RT.ldb").exists() {
        let save_files = collect_save_files(dir, &["lsd"]);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Maker 2000/2003".to_string(),
            engine_detail: "LCF (.lsd save format)".to_string(),
            save_dir: Some(dir.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 6. Unreal Engine 4/5 (check local Saved/SaveGames + %LOCALAPPDATA%\<Game>\Saved\SaveGames)
    if dir.join("Engine").join("Binaries").exists() || has_unreal_paks(dir) {
        let mut save_files = collect_save_files_recursive(dir, &["sav"], 4);
        let mut save_dir = None;
        if let Some(ue_app) = find_unreal_local_save_dir(&folder_name) {
            save_files.extend(collect_save_files_recursive(&ue_app, &["sav"], 2));
            save_dir = Some(ue_app.to_string_lossy().to_string());
        }
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Unreal Engine".to_string(),
            engine_detail: "UE4/UE5 (GVAS .sav)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 7. Godot Engine (check local saves + %APPDATA%\Godot\app_userdata\<Game>)
    if has_ext_in(dir, "pck") {
        let mut save_files = collect_save_files(dir, &["save", "sav", "json", "cfg", "tres"]);
        let mut save_dir = None;
        if let Some(gd_dir) = find_appdata_subdir("Godot\\app_userdata", &folder_name) {
            save_files.extend(collect_save_files_recursive(
                &gd_dir,
                &["save", "sav", "json", "cfg", "tres", "dat"],
                2,
            ));
            save_dir = Some(gd_dir.to_string_lossy().to_string());
        }
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Godot Engine".to_string(),
            engine_detail: "Godot (.pck bundle)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 8. Wolf RPG Editor
    if dir.join("Data.wolf").exists() || dir.join("Data").join("BasicData").exists() {
        let save_dir = existing_dir_or_none(dir.join("Save"))
            .or_else(|| existing_dir_or_none(dir.join("Data").join("Save")));
        let save_files = save_dir
            .as_ref()
            .map(|sd| collect_save_files(sd, &["sav"]))
            .unwrap_or_default();
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Wolf RPG Editor".to_string(),
            engine_detail: "WOLF RPG (.sav)".to_string(),
            save_dir: save_dir.map(|p| p.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 8b. RPG Developer Bakin (SmileBoom / C# .NET)
    if dir.join("data").join("bakinengine.dll").exists()
        || dir.join("data").join("data.rbpack").exists()
        || dir.join("bakinengine.dll").exists()
        || dir.join("data.rbpack").exists()
    {
        let save_dir = existing_dir_or_none(dir.join("data").join("savedata"))
            .or_else(|| existing_dir_or_none(dir.join("savedata")))
            .or_else(|| existing_dir_or_none(dir.join("SaveData")));
        let save_files = save_dir
            .as_ref()
            .map(|sd| collect_save_files(sd, &["sgs", "sav", "dat", "json"]))
            .unwrap_or_default();
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "RPG Developer Bakin".to_string(),
            engine_detail: "SmileBoom Bakin (.NET · bakinplayer.exe · .sgs)".to_string(),
            save_dir: save_dir.map(|p| p.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 9. SRPG Studio
    if dir.join("data.dts").exists() {
        let save_dir = existing_dir_or_none(dir.join("Save"));
        let save_files = save_dir
            .as_ref()
            .map(|sd| collect_save_files(sd, &["sav", "dat", "json"]))
            .unwrap_or_default();
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "SRPG Studio".to_string(),
            engine_detail: "SRPG Studio (data.dts)".to_string(),
            save_dir: save_dir.map(|p| p.to_string_lossy().to_string()),
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 10. GameMaker Studio (check local + %LOCALAPPDATA%\<Game>)
    if dir.join("data.win").exists() {
        let mut save_files = collect_save_files(dir, &["ini", "sav", "json", "dat"]);
        let mut save_dir = Some(dir.to_string_lossy().to_string());
        if let Some(gm_local) = find_local_appdata_dir(&folder_name) {
            save_files.extend(collect_save_files(&gm_local, &["ini", "sav", "json", "dat"]));
            save_dir = Some(gm_local.to_string_lossy().to_string());
        }
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "GameMaker".to_string(),
            engine_detail: "GameMaker Studio (data.win)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 11. Loose NW.js / HTML5 / Construct (nw.dll / nw_elf.dll + package.json)
    if (dir.join("nw.dll").exists() || dir.join("nw_elf.dll").exists())
        && (dir.join("package.json").exists() || dir.join("index.html").exists())
    {
        let pkg_meta = read_package_json_meta(&dir.join("package.json"));
        let is_construct = dir.join("c2runtime.js").exists()
            || dir.join("c3runtime.js").exists()
            || dir.join("scripts").join("c3runtime.js").exists();
        let save_dir = pkg_meta
            .as_ref()
            .and_then(|(pkg, _)| nw_package::find_nwjs_user_data_dir(pkg));
        let mut save_files = collect_save_files_recursive(dir, &["json", "sav", "save"], 2);
        if let Some(ref sd) = save_dir {
            save_files.extend(collect_save_files_recursive(
                Path::new(sd),
                &["json", "sav", "save"],
                2,
            ));
        }
        let name = pkg_meta
            .and_then(|(pkg, title)| title.or(Some(pkg)))
            .unwrap_or(folder_name);
        return Ok(DetectedEngine {
            name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: if is_construct {
                "NW.js / Construct".to_string()
            } else {
                "NW.js / HTML5".to_string()
            },
            engine_detail: "NW.js Unpacked (package.json)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 12. Electron / TyranoScript Game (resources/app.asar or resources/app)
    if dir.join("resources").join("app.asar").exists()
        || dir.join("resources").join("app").join("package.json").exists()
        || has_tyrano_markers(dir)
    {
        let is_tyrano = has_tyrano_markers(dir);
        let save_files = collect_save_files_recursive(dir, &["sav", "save", "json"], 2);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: if is_tyrano {
                "TyranoScript".to_string()
            } else {
                "Electron".to_string()
            },
            engine_detail: if is_tyrano {
                "TyranoBuilder / TyranoScript (Electron · URL-JSON .sav)".to_string()
            } else {
                "Chromium / Electron (resources/app.asar)".to_string()
            },
            save_dir: if is_tyrano {
                Some(dir.to_string_lossy().to_string())
            } else {
                None
            },
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 13. MonoGame / XNA / FNA (Stardew Valley, Celeste, Terraria, etc.)
    if dir.join("MonoGame.Framework.dll").exists()
        || dir.join("FNA.dll").exists()
        || dir.join("Microsoft.Xna.Framework.dll").exists()
    {
        let save_files = collect_save_files_recursive(dir, &["sav", "save", "json", "xml", "dat"], 2);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "MonoGame / XNA".to_string(),
            engine_detail: ".NET C# (MonoGame / FNA / XNA)".to_string(),
            save_dir: None,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 14. LÖVE2D (love.dll or *.love)
    if dir.join("love.dll").exists() || has_ext_in(dir, "love") {
        let mut save_files = collect_save_files(dir, &["sav", "save", "json", "lua", "dat"]);
        let mut save_dir = None;
        if let Some(love_dir) = find_appdata_subdir("LOVE", &folder_name) {
            save_files.extend(collect_save_files(&love_dir, &["sav", "save", "json", "lua", "dat"]));
            save_dir = Some(love_dir.to_string_lossy().to_string());
        }
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "LÖVE2D".to_string(),
            engine_detail: "Lua / LÖVE2D (love.dll)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 15. Clickteam Fusion
    if dir.join("mmfs2.dll").exists() || has_ext_in(dir, "ccn") || has_ext_in(dir, "cnc") {
        let mut save_files = collect_save_files(dir, &["ini", "sav", "arr", "dat"]);
        let mut save_dir = None;
        if let Some(mmf_dir) = find_appdata_exact("MMFApplications") {
            save_files.extend(collect_save_files(&mmf_dir, &["ini", "sav", "arr", "dat"]));
            save_dir = Some(mmf_dir.to_string_lossy().to_string());
        }
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Clickteam Fusion".to_string(),
            engine_detail: "Clickteam Fusion (MMF2 / Fusion 2.5)".to_string(),
            save_dir,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 16. Flash / Adobe AIR
    if dir.join("Adobe AIR").is_dir() || has_ext_in(dir, "swf") {
        let save_files = collect_save_files(dir, &["sol", "sav", "json", "xml"]);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Flash / AIR".to_string(),
            engine_detail: "Adobe AIR / SWF".to_string(),
            save_dir: None,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 17. Java / LibGDX
    if has_ext_in(dir, "jar") && (dir.join("jre").is_dir() || exe_path.is_some()) {
        let save_files = collect_save_files_recursive(dir, &["sav", "save", "json", "prefs", "dat"], 2);
        return Ok(DetectedEngine {
            name: folder_name,
            install_dir: dir.to_string_lossy().to_string(),
            exe_path,
            engine: "Java / LibGDX".to_string(),
            engine_detail: "JVM / JAR Game".to_string(),
            save_dir: None,
            save_files,
            unity_info: None,
            nw_info: None,
        });
    }

    // 18. Generic / Universal PC Game
    let save_files = collect_save_files_recursive(
        dir,
        &["sav", "save", "json", "es3", "xml", "ini", "rpgsave", "rmmzsave"],
        2,
    );
    Ok(DetectedEngine {
        name: folder_name,
        install_dir: dir.to_string_lossy().to_string(),
        exe_path,
        engine: "Generic PC".to_string(),
        engine_detail: "Universal Save Inspector & Memory Scanner".to_string(),
        save_dir: None,
        save_files,
        unity_info: None,
        nw_info: None,
    })
}

/// Recursively scans subdirectories (up to depth 4) of a root games folder to discover games,
/// skipping asset/runtime folders so deeply nested archives like `<Release>/<Title>/Game/` are found fast.
pub fn scan_games_folder(root: &Path) -> Result<Vec<DetectedEngine>, String> {
    if !root.exists() || !root.is_dir() {
        return Err(format!("Folder scan tidak ditemukan: {}", root.display()));
    }

    let mut results = Vec::new();
    let mut seen_dirs = std::collections::HashSet::new();
    scan_dir_recursive(root, 0, 4, &mut seen_dirs, &mut results);
    Ok(results)
}

fn should_skip_scan_subdir(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || lower.ends_with("_data")
        || matches!(
            lower.as_str(),
            "img"
                | "audio"
                | "movies"
                | "locales"
                | "swiftshader"
                | "shadercache"
                | "node_modules"
                | "managed"
                | "monobleedingedge"
                | "il2cpp_data"
                | "streamingassets"
                | "bepinex"
                | "engine"
                | "binaries"
                | "content"
                | "saved"
                | "save"
                | "saves"
                | "savedata"
                | "data"
                | "datatl"
                | "js"
                | "www"
                | "resources"
                | "artbook"
                | "lib"
                | "plugins"
                | "renpy"
                | "d3d12"
                | "fonts"
                | "icon"
        )
}

fn scan_dir_recursive(
    parent: &Path,
    depth: usize,
    max_depth: usize,
    seen_dirs: &mut std::collections::HashSet<String>,
    results: &mut Vec<DetectedEngine>,
) {
    if depth >= max_depth {
        return;
    }
    let entries = match fs::read_dir(parent) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if should_skip_scan_subdir(&name) {
            continue;
        }

        if let Ok(detected) = detect_game_in_dir(&path) {
            if detected.engine != "Generic PC" {
                let key = detected.install_dir.to_lowercase();
                if seen_dirs.insert(key) {
                    results.push(detected);
                }
                // Stop descending once a known engine root is matched
                continue;
            }
            if detected.exe_path.is_some() {
                // Keep as candidate unless a deeper known-engine subfolder exists
                let before = results.len();
                scan_dir_recursive(&path, depth + 1, max_depth, seen_dirs, results);
                if results.len() == before {
                    let key = detected.install_dir.to_lowercase();
                    if seen_dirs.insert(key) {
                        results.push(detected);
                    }
                }
                continue;
            }
        }

        scan_dir_recursive(&path, depth + 1, max_depth, seen_dirs, results);
    }
}

fn detect_unity(dir: &Path) -> Option<UnityInfo> {
    let has_unity_player = dir.join("UnityPlayer.dll").exists();
    let mut data_dir: Option<PathBuf> = None;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with("_Data")
                        && (p.join("globalgamemanagers").exists()
                            || p.join("data.unity3d").exists()
                            || p.join("Managed").exists()
                            || p.join("il2cpp_data").exists()
                            || p.join("app.info").exists())
                    {
                        data_dir = Some(p);
                        break;
                    }
                }
            }
        }
    }

    if !has_unity_player && data_dir.is_none() {
        return None;
    }

    let is_il2cpp = dir.join("GameAssembly.dll").exists()
        || data_dir
            .as_ref()
            .map(|d| d.join("il2cpp_data").exists())
            .unwrap_or(false);
    let is_mono = dir.join("MonoBleedingEdge").exists()
        || dir.join("Mono").exists()
        || data_dir
            .as_ref()
            .map(|d| d.join("Managed").join("Assembly-CSharp.dll").exists())
            .unwrap_or(false);

    let backend = if is_il2cpp {
        "IL2CPP".to_string()
    } else if is_mono {
        "Mono".to_string()
    } else {
        "Unknown".to_string()
    };

    // Parse <Game>_Data/app.info (Line 1: CompanyName, Line 2: ProductName)
    let mut company_name: Option<String> = None;
    let mut product_name: Option<String> = None;
    if let Some(ref dd) = data_dir {
        if let Ok(content) = fs::read_to_string(dd.join("app.info")) {
            let mut lines = content.lines();
            if let Some(c) = lines.next() {
                let trimmed = c.trim();
                if !trimmed.is_empty() {
                    company_name = Some(trimmed.to_string());
                }
            }
            if let Some(p) = lines.next() {
                let trimmed = p.trim();
                if !trimmed.is_empty() {
                    product_name = Some(trimmed.to_string());
                }
            }
        }
    }

    // Check LocalLow save folder
    let mut locallow_save_dir: Option<String> = None;
    let mut registry_key: Option<String> = None;
    if let (Some(ref c), Some(ref p)) = (&company_name, &product_name) {
        registry_key = Some(format!("HKCU\\Software\\{c}\\{p}"));
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            let ll_path = PathBuf::from(user_profile)
                .join("AppData")
                .join("LocalLow")
                .join(c)
                .join(p);
            if ll_path.exists() && ll_path.is_dir() {
                locallow_save_dir = Some(ll_path.to_string_lossy().to_string());
            }
        }
    }

    let bepinex_installed = dir
        .join("BepInEx")
        .join("core")
        .join("BepInEx.Core.dll")
        .exists()
        || dir.join("BepInEx").is_dir();

    Some(UnityInfo {
        backend,
        company_name,
        product_name,
        data_dir: data_dir.map(|d| d.to_string_lossy().to_string()),
        bepinex_installed,
        locallow_save_dir,
        registry_key,
    })
}

fn find_primary_exe(dir: &Path) -> Option<String> {
    let ignored = [
        "unitycrashhandler64.exe",
        "unitycrashhandler32.exe",
        "unins000.exe",
        "uninstall.exe",
        "crashreportclient.exe",
        "notification_helper.exe",
        "chromedriver.exe",
        "nwjc.exe",
        "payload.exe",
        "config.exe",
    ];
    let mut candidates: Vec<(u64, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    if ext.eq_ignore_ascii_case("exe") {
                        let fname = p
                            .file_name()
                            .map(|f| f.to_string_lossy().to_lowercase())
                            .unwrap_or_default();
                        if ignored.contains(&fname.as_str())
                            || fname.ends_with("wrapper.exe")
                            || fname.starts_with("fix-lag")
                            || fname.contains("savedata")
                            || fname.contains("セーブデータ")
                            || fname.contains("存档目录")
                        {
                            continue;
                        }
                        if fname == "game.exe" || fname == "gamepro.exe" {
                            return Some(p.to_string_lossy().to_string());
                        }
                        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                        candidates.push((size, p));
                    }
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.first().map(|(_, p)| p.to_string_lossy().to_string())
}

fn has_tyrano_markers(dir: &Path) -> bool {
    if dir.join("tyrano").is_dir()
        || dir.join("resources").join("app").join("tyrano").is_dir()
    {
        return true;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    let lower = name.to_lowercase();
                    if lower.ends_with(".sav")
                        && (lower.contains("_tyrano_") || lower.ends_with("_sf.sav"))
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn find_rpgm_base_dir(dir: &Path, core_js: &str) -> Option<(PathBuf, &'static str)> {
    let candidates: [(PathBuf, &'static str); 4] = [
        (dir.join("www"), "www/ layout"),
        (dir.to_path_buf(), "root layout"),
        (dir.join("bin").join("www"), "bin/www/ layout"),
        (dir.join("bin"), "bin/ layout"),
    ];
    for (base, label) in candidates {
        if base.join("js").join(core_js).is_file() {
            return Some((base, label));
        }
    }
    None
}

fn read_rpgm_title(system_json: PathBuf) -> Option<String> {
    let raw = fs::read_to_string(system_json).ok()?;
    let val: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    val.get("gameTitle")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_package_json_meta(pkg_json: &Path) -> Option<(String, Option<String>)> {
    let raw = fs::read_to_string(pkg_json).ok()?;
    let val: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let pkg = val
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    let title = val
        .pointer("/window/title")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Some((pkg, title))
}

fn normalize_name_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn find_matching_subdir(root: &Path, hint: &str) -> Option<PathBuf> {
    let hint_key = normalize_name_key(hint);
    if hint_key.len() < 3 || !root.is_dir() {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                let k = normalize_name_key(name);
                if k == hint_key || (k.len() >= 4 && (hint_key.contains(&k) || k.contains(&hint_key))) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn find_unreal_local_save_dir(game_hint: &str) -> Option<PathBuf> {
    let local_app = std::env::var("LOCALAPPDATA").ok()?;
    let matched = find_matching_subdir(Path::new(&local_app), game_hint)?;
    let sg = matched.join("Saved").join("SaveGames");
    if sg.is_dir() {
        Some(sg)
    } else {
        None
    }
}

fn find_local_appdata_dir(game_hint: &str) -> Option<PathBuf> {
    let local_app = std::env::var("LOCALAPPDATA").ok()?;
    find_matching_subdir(Path::new(&local_app), game_hint)
}

fn find_appdata_subdir(base_rel: &str, game_hint: &str) -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let base = PathBuf::from(appdata).join(base_rel);
    find_matching_subdir(&base, game_hint)
}

fn find_appdata_exact(rel: &str) -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    let p = PathBuf::from(appdata).join(rel);
    if p.is_dir() {
        Some(p)
    } else {
        None
    }
}

fn existing_dir_or_none(p: PathBuf) -> Option<PathBuf> {
    if p.exists() && p.is_dir() {
        Some(p)
    } else {
        None
    }
}

fn has_ext_in(dir: &Path, ext_target: &str) -> bool {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case(ext_target) {
                    return true;
                }
            }
        }
    }
    false
}

fn has_unreal_paks(dir: &Path) -> bool {
    // Never mistake Chromium / NW.js / Electron resource .pak files for Unreal Engine!
    if dir.join("nw.dll").exists()
        || dir.join("nw_elf.dll").exists()
        || dir.join("resources.pak").exists()
        || dir.join("nw_100_percent.pak").exists()
        || dir.join("chrome_100_percent.pak").exists()
    {
        return false;
    }
    for entry in walkdir::WalkDir::new(dir).max_depth(4).into_iter().flatten() {
        if entry.file_type().is_file() {
            let p = entry.path();
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("pak") {
                    let path_lower = p.to_string_lossy().replace('\\', "/").to_lowercase();
                    let fname = p
                        .file_name()
                        .map(|f| f.to_string_lossy().to_lowercase())
                        .unwrap_or_default();
                    // Skip Chromium/NW.js/Electron/CEF .pak files
                    if path_lower.contains("/locales/")
                        || fname.starts_with("nw_")
                        || fname.starts_with("chrome_")
                        || fname.starts_with("cef_")
                        || fname.starts_with("headless_")
                        || fname == "resources.pak"
                    {
                        continue;
                    }
                    // Require Unreal Content/Paks folder or pakchunk/Windows naming
                    if path_lower.contains("/paks/")
                        || path_lower.contains("/content/")
                        || fname.contains("pakchunk")
                        || fname.contains("-windows")
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn collect_save_files(dir: &Path, allowed_exts: &[&str]) -> Vec<SaveFileCandidate> {
    collect_save_files_recursive(dir, allowed_exts, 2)
}

pub fn collect_save_files_recursive(
    dir: &Path,
    allowed_exts: &[&str],
    max_depth: usize,
) -> Vec<SaveFileCandidate> {
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(dir)
        .max_depth(max_depth)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();

        if !allowed_exts.iter().any(|a| *a == ext) {
            continue;
        }

        // Skip huge files (> 25 MB) and obvious non-save files
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() == 0 || meta.len() > 25 * 1024 * 1024 {
            continue;
        }

        let file_name = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        let lower_path = path.to_string_lossy().replace('\\', "/").to_lowercase();
        if lower_path.contains("/unity/shadervariantanalytics/")
            || lower_path.contains("/analytics/")
        {
            continue;
        }

        let lower_name = file_name.to_lowercase();
        if lower_name == "package.json"
            || lower_name == "tsconfig.json"
            || lower_name == "player.log"
            || lower_name == "player-prev.log"
            || lower_name == "output_log.txt"
            || lower_name == "boot.config"
            || lower_name == "shaderruntimeinfoevent.json"
            || lower_name.ends_with(".log.txt")
        {
            continue;
        }

        let modified_at = meta
            .modified()
            .ok()
            .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339())
            .unwrap_or_default();

        let format_hint = if ext == "sav"
            && (lower_name.contains("_tyrano_") || lower_name.ends_with("_sf.sav"))
        {
            "TyranoScript (URL-JSON)"
        } else {
            match ext.as_str() {
                "rpgsave" => "RPG Maker MV (LZString)",
                "rmmzsave" => "RPG Maker MZ (pako)",
                "es3" => "Unity Easy Save 3",
                "json" => "JSON",
                "xml" => "XML",
                "ini" => "INI",
                "sgs" => "RPG Developer Bakin",
                "sav" => "Binary / GVAS / Save",
                "rvdata2" | "rvdata" | "rxdata" => "Ruby Marshal",
                _ => "Auto-Detect",
            }
        }
        .to_string();

        out.push(SaveFileCandidate {
            path: path.to_string_lossy().to_string(),
            file_name,
            size_bytes: meta.len(),
            modified_at,
            format_hint,
        });
    }
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn detects_packed_nw_electron_monogame_and_love2d() {
        let base = std::env::temp_dir().join(format!("rinig_eng_test_{}", uuid::Uuid::new_v4()));

        // 1. Construct .nw
        let nw_dir = base.join("ConstructNwGame");
        fs::create_dir_all(&nw_dir).unwrap();
        {
            let f = fs::File::create(nw_dir.join("package.nw")).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.start_file("package.json", opts).unwrap();
            zw.write_all(br#"{"name":"c3-demo","window":{"title":"C3 Platformer"}}"#)
                .unwrap();
            zw.start_file("scripts/c3runtime.js", opts).unwrap();
            zw.write_all(b"// c3").unwrap();
            zw.finish().unwrap();
        }
        let d_nw = detect_game_in_dir(&nw_dir).unwrap();
        assert_eq!(d_nw.engine, "NW.js / Construct");
        assert_eq!(d_nw.name, "C3 Platformer");
        assert!(d_nw.nw_info.is_some());

        // 2. Electron
        let elec_dir = base.join("ElectronIndie");
        fs::create_dir_all(elec_dir.join("resources")).unwrap();
        fs::write(elec_dir.join("resources").join("app.asar"), b"asar").unwrap();
        let d_elec = detect_game_in_dir(&elec_dir).unwrap();
        assert_eq!(d_elec.engine, "Electron");

        // 3. MonoGame
        let mg_dir = base.join("MonoGameTitle");
        fs::create_dir_all(&mg_dir).unwrap();
        fs::write(mg_dir.join("MonoGame.Framework.dll"), b"dll").unwrap();
        let d_mg = detect_game_in_dir(&mg_dir).unwrap();
        assert_eq!(d_mg.engine, "MonoGame / XNA");

        // 4. LOVE2D
        let love_dir = base.join("LoveGame");
        fs::create_dir_all(&love_dir).unwrap();
        fs::write(love_dir.join("love.dll"), b"dll").unwrap();
        let d_love = detect_game_in_dir(&love_dir).unwrap();
        assert_eq!(d_love.engine, "LÖVE2D");

        // 5. RPG Maker MZ inside bin/www/ with Chromium .pak files (must NOT trigger Unreal!)
        let mz_bin = base.join("MyMZGame").join("bin");
        fs::create_dir_all(mz_bin.join("www").join("js")).unwrap();
        fs::create_dir_all(mz_bin.join("www").join("data")).unwrap();
        fs::write(mz_bin.join("nw_100_percent.pak"), b"pak").unwrap();
        fs::write(mz_bin.join("resources.pak"), b"pak").unwrap();
        fs::write(mz_bin.join("www").join("js").join("rmmz_core.js"), b"// mz").unwrap();
        fs::write(
            mz_bin.join("www").join("data").join("System.json"),
            br#"{"gameTitle":"Simple MZ Title"}"#,
        )
        .unwrap();
        let d_mz_bin = detect_game_in_dir(&mz_bin).unwrap();
        assert_eq!(d_mz_bin.engine, "RPG Maker MZ");
        assert_eq!(d_mz_bin.name, "Simple MZ Title");

        let d_mz_parent = detect_game_in_dir(&base.join("MyMZGame")).unwrap();
        assert_eq!(d_mz_parent.engine, "RPG Maker MZ");
        assert_eq!(d_mz_parent.name, "Simple MZ Title");

        // 6. RPG Developer Bakin
        let bakin_dir = base.join("BakinGame");
        fs::create_dir_all(bakin_dir.join("data").join("savedata")).unwrap();
        fs::write(bakin_dir.join("bakin_launcher.exe"), b"exe").unwrap();
        fs::write(bakin_dir.join("data").join("bakinengine.dll"), b"dll").unwrap();
        fs::write(bakin_dir.join("data").join("bakinplayer.pak"), b"pak").unwrap();
        fs::write(
            bakin_dir.join("data").join("savedata").join("Save_00.sgs"),
            b"YUKRDATA",
        )
        .unwrap();
        let d_bakin = detect_game_in_dir(&bakin_dir).unwrap();
        assert_eq!(d_bakin.engine, "RPG Developer Bakin");
        assert_eq!(d_bakin.save_files.len(), 1);
        assert_eq!(d_bakin.save_files[0].format_hint, "RPG Developer Bakin");

        // 7. TyranoScript (Electron)
        let tyrano_dir = base.join("TyranoGame");
        fs::create_dir_all(tyrano_dir.join("resources")).unwrap();
        fs::write(tyrano_dir.join("resources").join("app.asar"), b"asar").unwrap();
        fs::write(tyrano_dir.join("Game_sf.sav"), b"%7B%22ok%22%3Atrue%7D").unwrap();
        let d_tyrano = detect_game_in_dir(&tyrano_dir).unwrap();
        assert_eq!(d_tyrano.engine, "TyranoScript");
        assert_eq!(d_tyrano.save_files.len(), 1);
        assert_eq!(d_tyrano.save_files[0].format_hint, "TyranoScript (URL-JSON)");

        // 8. Recursive depth-4 scan_games_folder + Wolf RPG Pro GamePro.exe priority over Config.exe
        let nested_root = base.join("NestedScanRoot");
        let wolf_nested = nested_root
            .join("DragonBlood")
            .join("english")
            .join("RJ01219535");
        fs::create_dir_all(wolf_nested.join("Data").join("BasicData")).unwrap();
        fs::write(wolf_nested.join("Config.exe"), vec![0u8; 500]).unwrap();
        fs::write(wolf_nested.join("GamePro.exe"), vec![0u8; 100]).unwrap();

        let mz_nested = nested_root
            .join("UntilMaster")
            .join("RJ01671421")
            .join("SubTitle")
            .join("Game");
        fs::create_dir_all(mz_nested.join("js")).unwrap();
        fs::write(mz_nested.join("js").join("rmmz_core.js"), b"// mz").unwrap();

        let found = scan_games_folder(&nested_root).unwrap();
        assert_eq!(found.len(), 2);
        let found_wolf = found.iter().find(|g| g.engine == "Wolf RPG Editor").unwrap();
        assert!(found_wolf.exe_path.as_deref().unwrap().ends_with("GamePro.exe"));
        assert!(found.iter().any(|g| g.engine == "RPG Maker MZ"));

        let _ = fs::remove_dir_all(&base);
    }
}
