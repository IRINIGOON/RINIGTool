use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::lzstring;
use crate::nw_package;
use crate::paths::PortablePaths;
use flate2::read::{DeflateDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, ZlibEncoder};
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmActorView {
    pub id: usize,
    pub name: String,
    pub nickname: String,
    pub level: i64,
    pub hp: i64,
    pub mp: i64,
    pub tp: i64,
    pub param_plus: Vec<i64>, // 8 stats: MHP, MMP, ATK, DEF, MAT, MDF, AGI, LUK
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmInventoryEntry {
    pub id: usize,
    pub name: String,
    pub quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmCatalogItem {
    pub id: usize,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmSwitchEntry {
    pub id: usize,
    pub name: String,
    pub value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmVariableEntry {
    pub id: usize,
    pub name: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmSaveView {
    pub path: String,
    pub format: String, // "mv_lzstring" | "mz_zlib" | "mz_deflate" | "plain_json"
    pub gold: i64,
    pub steps: i64,
    pub actors: Vec<RpgmActorView>,
    pub items: Vec<RpgmInventoryEntry>,
    pub weapons: Vec<RpgmInventoryEntry>,
    pub armors: Vec<RpgmInventoryEntry>,
    pub item_catalog: Vec<RpgmCatalogItem>,
    pub weapon_catalog: Vec<RpgmCatalogItem>,
    pub armor_catalog: Vec<RpgmCatalogItem>,
    pub switches: Vec<RpgmSwitchEntry>,
    pub variables: Vec<RpgmVariableEntry>,
    pub raw_json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmActorPatch {
    pub id: usize,
    pub level: Option<i64>,
    pub hp: Option<i64>,
    pub mp: Option<i64>,
    pub tp: Option<i64>,
    pub param_plus: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmInventoryPatch {
    pub id: usize,
    pub quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmSwitchPatch {
    pub id: usize,
    pub value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmVariablePatch {
    pub id: usize,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmSavePatch {
    pub gold: Option<i64>,
    pub steps: Option<i64>,
    pub actors: Vec<RpgmActorPatch>,
    pub items: Vec<RpgmInventoryPatch>,
    pub weapons: Vec<RpgmInventoryPatch>,
    pub armors: Vec<RpgmInventoryPatch>,
    pub switches: Vec<RpgmSwitchPatch>,
    pub variables: Vec<RpgmVariablePatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffEntry {
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveApplyResult {
    pub backup: BackupRecord,
    pub diffs: Vec<DiffEntry>,
}

pub fn decode_rpgm_file(path: &Path) -> Result<(String, Value), String> {
    let raw_bytes = fs::read(path).map_err(|e| format!("Gagal membaca file save: {e}"))?;

    // 1. Try plain UTF-8 JSON first (in case uncompressed)
    if let Ok(s) = std::str::from_utf8(&raw_bytes) {
        let trimmed = s.trim_start_matches('\u{feff}').trim();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                return Ok(("plain_json".to_string(), val));
            }
        }
    }

    // 2. Try Zlib (RPG Maker MZ pako.deflate default)
    {
        let mut decoder = ZlibDecoder::new(&raw_bytes[..]);
        let mut out = String::new();
        if decoder.read_to_string(&mut out).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(out.trim_start_matches('\u{feff}')) {
                return Ok(("mz_zlib".to_string(), val));
            }
        }
    }

    // 3. Try Raw Deflate (RPG Maker MZ pako raw)
    {
        let mut decoder = DeflateDecoder::new(&raw_bytes[..]);
        let mut out = String::new();
        if decoder.read_to_string(&mut out).is_ok() {
            if let Ok(val) = serde_json::from_str::<Value>(out.trim_start_matches('\u{feff}')) {
                return Ok(("mz_deflate".to_string(), val));
            }
        }
    }

    // 4. Try LZ-String Base64 (RPG Maker MV .rpgsave)
    if let Ok(s) = std::str::from_utf8(&raw_bytes) {
        if let Ok(decompressed) = lzstring::decompress_from_base64(s) {
            if let Ok(val) = serde_json::from_str::<Value>(decompressed.trim_start_matches('\u{feff}'))
            {
                return Ok(("mv_lzstring".to_string(), val));
            }
        }
    }

    Err("Format file RPG Maker tidak dikenali (bukan LZString MV, pako MZ, atau JSON).".to_string())
}

pub fn encode_rpgm_file(format: &str, json: &Value) -> Result<Vec<u8>, String> {
    let serialized = serde_json::to_string(json)
        .map_err(|e| format!("Gagal serialisasi JSON RPG Maker: {e}"))?;

    match format {
        "mv_lzstring" => Ok(lzstring::compress_to_base64(&serialized).into_bytes()),
        "mz_zlib" => {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(serialized.as_bytes())
                .map_err(|e| format!("Gagal kompresi zlib MZ: {e}"))?;
            encoder
                .finish()
                .map_err(|e| format!("Gagal finalisasi zlib MZ: {e}"))
        }
        "mz_deflate" => {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(serialized.as_bytes())
                .map_err(|e| format!("Gagal kompresi deflate MZ: {e}"))?;
            encoder
                .finish()
                .map_err(|e| format!("Gagal finalisasi deflate MZ: {e}"))
        }
        "plain_json" => Ok(serialized.into_bytes()),
        other => Err(format!("Format encode tidak didukung: {other}")),
    }
}

pub fn load_rpgm_save(path: &Path, install_dir: Option<&Path>) -> Result<RpgmSaveView, String> {
    let (format, root) = decode_rpgm_file(path)?;
    let data_dir = resolve_rpgm_data_dir(path, install_dir);

    let item_names = load_named_catalog(data_dir.as_deref(), install_dir, "Items.json");
    let weapon_names = load_named_catalog(data_dir.as_deref(), install_dir, "Weapons.json");
    let armor_names = load_named_catalog(data_dir.as_deref(), install_dir, "Armors.json");
    let (switch_names, variable_names) = load_system_names(data_dir.as_deref(), install_dir);

    let gold = root
        .pointer("/party/_gold")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let steps = root
        .pointer("/party/_steps")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    // Actors
    let mut actors = Vec::new();
    if let Some(arr) = root.pointer("/actors/_data").and_then(|v| v.as_array()) {
        for (idx, item) in arr.iter().enumerate() {
            if idx == 0 || item.is_null() {
                continue;
            }
            let obj = match item.as_object() {
                Some(o) => o,
                None => continue,
            };
            let id = obj
                .get("_actorId")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .unwrap_or(idx);
            let name = obj
                .get("_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let nickname = obj
                .get("_nickname")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let level = obj.get("_level").and_then(|v| v.as_i64()).unwrap_or(1);
            let hp = obj.get("_hp").and_then(|v| v.as_i64()).unwrap_or(0);
            let mp = obj.get("_mp").and_then(|v| v.as_i64()).unwrap_or(0);
            let tp = obj.get("_tp").and_then(|v| v.as_i64()).unwrap_or(0);
            let mut param_plus = obj
                .get("_paramPlus")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|n| n.as_i64().unwrap_or(0)).collect::<Vec<_>>())
                .unwrap_or_else(|| vec![0; 8]);
            while param_plus.len() < 8 {
                param_plus.push(0);
            }

            actors.push(RpgmActorView {
                id,
                name: if name.is_empty() {
                    format!("Actor #{id}")
                } else {
                    name
                },
                nickname,
                level,
                hp,
                mp,
                tp,
                param_plus,
            });
        }
    }

    // Inventory
    let items = extract_inventory(root.pointer("/party/_items"), &item_names, "Item");
    let weapons = extract_inventory(root.pointer("/party/_weapons"), &weapon_names, "Weapon");
    let armors = extract_inventory(root.pointer("/party/_armors"), &armor_names, "Armor");

    // Switches
    let mut switches = Vec::new();
    let sw_arr = root
        .pointer("/switches/_data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let sw_len = sw_arr.len().max(switch_names.len());
    for id in 1..sw_len {
        let name = switch_names.get(id).cloned().unwrap_or_default();
        let val = sw_arr
            .get(id)
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !name.is_empty() || val || id <= 50 {
            switches.push(RpgmSwitchEntry {
                id,
                name: if name.is_empty() {
                    format!("Switch #{id:04}")
                } else {
                    name
                },
                value: val,
            });
        }
    }

    // Variables
    let mut variables = Vec::new();
    let var_arr = root
        .pointer("/variables/_data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let var_len = var_arr.len().max(variable_names.len());
    for id in 1..var_len {
        let name = variable_names.get(id).cloned().unwrap_or_default();
        let val = var_arr.get(id).cloned().unwrap_or(Value::Null);
        let has_val = !val.is_null() && val != Value::from(0);
        if !name.is_empty() || has_val || id <= 50 {
            variables.push(RpgmVariableEntry {
                id,
                name: if name.is_empty() {
                    format!("Variable #{id:04}")
                } else {
                    name
                },
                value: if val.is_null() { Value::from(0) } else { val },
            });
        }
    }

    Ok(RpgmSaveView {
        path: path.to_string_lossy().to_string(),
        format,
        gold,
        steps,
        actors,
        items,
        weapons,
        armors,
        item_catalog: to_catalog(&item_names),
        weapon_catalog: to_catalog(&weapon_names),
        armor_catalog: to_catalog(&armor_names),
        switches,
        variables,
        raw_json: root,
    })
}

pub fn preview_and_apply_rpgm_patch(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    patch: &RpgmSavePatch,
    dry_run: bool,
) -> Result<(Vec<DiffEntry>, Option<BackupRecord>), String> {
    let (format, mut root) = decode_rpgm_file(save_path)?;
    let mut diffs: Vec<DiffEntry> = Vec::new();

    // Gold
    if let Some(new_gold) = patch.gold {
        let old_gold = root
            .pointer("/party/_gold")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if old_gold != new_gold {
            diffs.push(DiffEntry {
                field: "Party Gold".to_string(),
                before: old_gold.to_string(),
                after: new_gold.to_string(),
            });
            if let Some(party) = root.get_mut("party").and_then(|v| v.as_object_mut()) {
                party.insert("_gold".to_string(), Value::from(new_gold));
            }
        }
    }

    // Steps
    if let Some(new_steps) = patch.steps {
        let old_steps = root
            .pointer("/party/_steps")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if old_steps != new_steps {
            diffs.push(DiffEntry {
                field: "Party Steps".to_string(),
                before: old_steps.to_string(),
                after: new_steps.to_string(),
            });
            if let Some(party) = root.get_mut("party").and_then(|v| v.as_object_mut()) {
                party.insert("_steps".to_string(), Value::from(new_steps));
            }
        }
    }

    // Actors
    if let Some(arr) = root
        .get_mut("actors")
        .and_then(|v| v.get_mut("_data"))
        .and_then(|v| v.as_array_mut())
    {
        for ap in &patch.actors {
            if let Some(actor_obj) = arr.get_mut(ap.id).and_then(|v| v.as_object_mut()) {
                let actor_name = actor_obj
                    .get("_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Actor")
                    .to_string();

                apply_i64_field(actor_obj, "_level", ap.level, &format!("{actor_name} Level"), &mut diffs);
                apply_i64_field(actor_obj, "_hp", ap.hp, &format!("{actor_name} HP"), &mut diffs);
                apply_i64_field(actor_obj, "_mp", ap.mp, &format!("{actor_name} MP"), &mut diffs);
                apply_i64_field(actor_obj, "_tp", ap.tp, &format!("{actor_name} TP"), &mut diffs);

                if let Some(ref new_params) = ap.param_plus {
                    let old_params: Vec<i64> = actor_obj
                        .get("_paramPlus")
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().map(|n| n.as_i64().unwrap_or(0)).collect())
                        .unwrap_or_else(|| vec![0; 8]);
                    if old_params != *new_params {
                        diffs.push(DiffEntry {
                            field: format!("{actor_name} ParamPlus"),
                            before: format!("{old_params:?}"),
                            after: format!("{new_params:?}"),
                        });
                        actor_obj.insert(
                            "_paramPlus".to_string(),
                            Value::Array(new_params.iter().map(|&n| Value::from(n)).collect()),
                        );
                    }
                }
            }
        }
    }

    // Inventory bags
    apply_inventory_bag(&mut root, "_items", "Item", &patch.items, &mut diffs);
    apply_inventory_bag(&mut root, "_weapons", "Weapon", &patch.weapons, &mut diffs);
    apply_inventory_bag(&mut root, "_armors", "Armor", &patch.armors, &mut diffs);

    // Switches
    if !patch.switches.is_empty() {
        if let Some(arr) = root
            .get_mut("switches")
            .and_then(|v| v.get_mut("_data"))
            .and_then(|v| v.as_array_mut())
        {
            for sp in &patch.switches {
                while arr.len() <= sp.id {
                    arr.push(Value::Null);
                }
                let old_val = arr[sp.id].as_bool().unwrap_or(false);
                if old_val != sp.value {
                    diffs.push(DiffEntry {
                        field: format!("Switch #{:04}", sp.id),
                        before: old_val.to_string(),
                        after: sp.value.to_string(),
                    });
                    arr[sp.id] = Value::Bool(sp.value);
                }
            }
        }
    }

    // Variables
    if !patch.variables.is_empty() {
        if let Some(arr) = root
            .get_mut("variables")
            .and_then(|v| v.get_mut("_data"))
            .and_then(|v| v.as_array_mut())
        {
            for vp in &patch.variables {
                while arr.len() <= vp.id {
                    arr.push(Value::Null);
                }
                let old_val = if arr[vp.id].is_null() {
                    Value::from(0)
                } else {
                    arr[vp.id].clone()
                };
                if old_val != vp.value {
                    diffs.push(DiffEntry {
                        field: format!("Variable #{:04}", vp.id),
                        before: old_val.to_string(),
                        after: vp.value.to_string(),
                    });
                    arr[vp.id] = vp.value.clone();
                }
            }
        }
    }

    if dry_run {
        return Ok((diffs, None));
    }

    // Mandatory auto-backup before writing!
    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        &format!("Auto-backup sebelum edit ({} perubahan)", diffs.len()),
        "auto",
    )?;

    let encoded = encode_rpgm_file(&format, &root)?;
    fs::write(save_path, encoded).map_err(|e| format!("Gagal menulis save RPG Maker: {e}"))?;

    Ok((diffs, Some(backup_rec)))
}

fn apply_i64_field(
    obj: &mut Map<String, Value>,
    key: &str,
    new_val: Option<i64>,
    label: &str,
    diffs: &mut Vec<DiffEntry>,
) {
    if let Some(nv) = new_val {
        let ov = obj.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
        if ov != nv {
            diffs.push(DiffEntry {
                field: label.to_string(),
                before: ov.to_string(),
                after: nv.to_string(),
            });
            obj.insert(key.to_string(), Value::from(nv));
        }
    }
}

fn apply_inventory_bag(
    root: &mut Value,
    bag_key: &str,
    label_prefix: &str,
    patches: &[RpgmInventoryPatch],
    diffs: &mut Vec<DiffEntry>,
) {
    if patches.is_empty() {
        return;
    }
    if let Some(party) = root.get_mut("party").and_then(|v| v.as_object_mut()) {
        let bag = party
            .entry(bag_key.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Some(bag_obj) = bag.as_object_mut() {
            for p in patches {
                let id_key = p.id.to_string();
                let old_qty = bag_obj.get(&id_key).and_then(|v| v.as_i64()).unwrap_or(0);
                if old_qty != p.quantity {
                    diffs.push(DiffEntry {
                        field: format!("{label_prefix} #{}", p.id),
                        before: old_qty.to_string(),
                        after: p.quantity.to_string(),
                    });
                    if p.quantity <= 0 {
                        bag_obj.remove(&id_key);
                    } else {
                        bag_obj.insert(id_key, Value::from(p.quantity));
                    }
                }
            }
        }
    }
}

fn extract_inventory(
    val: Option<&Value>,
    names: &HashMap<usize, String>,
    prefix: &str,
) -> Vec<RpgmInventoryEntry> {
    let mut out = Vec::new();
    if let Some(obj) = val.and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Ok(id) = k.parse::<usize>() {
                let qty = v.as_i64().unwrap_or(0);
                let name = names
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| format!("{prefix} #{id}"));
                out.push(RpgmInventoryEntry {
                    id,
                    name,
                    quantity: qty,
                });
            }
        }
    }
    out.sort_by_key(|e| e.id);
    out
}

fn to_catalog(map: &HashMap<usize, String>) -> Vec<RpgmCatalogItem> {
    let mut out: Vec<RpgmCatalogItem> = map
        .iter()
        .map(|(&id, name)| RpgmCatalogItem {
            id,
            name: name.clone(),
        })
        .collect();
    out.sort_by_key(|i| i.id);
    out
}

fn resolve_rpgm_data_dir(save_path: &Path, install_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(inst) = install_dir {
        for cand in [
            inst.join("www").join("data"),
            inst.join("data"),
            inst.join("bin").join("www").join("data"),
            inst.join("bin").join("data"),
        ] {
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    // Fallback: relative to save file (e.g. .../save/file1.rpgsave -> .../data)
    let parent = save_path.parent()?.parent()?;
    let candidate = parent.join("data");
    if candidate.is_dir() {
        return Some(candidate);
    }
    None
}

fn read_rpgm_data_json(
    data_dir: Option<&Path>,
    install_dir: Option<&Path>,
    file_name: &str,
) -> Option<String> {
    if let Some(dir) = data_dir {
        if let Ok(raw) = fs::read_to_string(dir.join(file_name)) {
            return Some(raw);
        }
    }
    if let Some(inst) = install_dir {
        if let Some(raw) = nw_package::read_rpgm_json_from_nw(inst, file_name)
            .or_else(|| nw_package::read_rpgm_json_from_nw(&inst.join("bin"), file_name))
        {
            return Some(raw);
        }
    }
    None
}

fn load_named_catalog(
    data_dir: Option<&Path>,
    install_dir: Option<&Path>,
    file_name: &str,
) -> HashMap<usize, String> {
    let mut map = HashMap::new();
    let Some(raw) = read_rpgm_data_json(data_dir, install_dir, file_name) else {
        return map;
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}'))
    else {
        return map;
    };
    for (idx, entry) in arr.iter().enumerate() {
        if idx == 0 || entry.is_null() {
            continue;
        }
        if let Some(name) = entry.get("name").and_then(|v| v.as_str()) {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                map.insert(idx, trimmed.to_string());
            }
        }
    }
    map
}

fn load_system_names(
    data_dir: Option<&Path>,
    install_dir: Option<&Path>,
) -> (Vec<String>, Vec<String>) {
    let Some(raw) = read_rpgm_data_json(data_dir, install_dir, "System.json") else {
        return (Vec::new(), Vec::new());
    };
    let Ok(val) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
        return (Vec::new(), Vec::new());
    };

    let switches = val
        .get("switches")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();

    let variables = val
        .get("variables")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();

    (switches, variables)
}
