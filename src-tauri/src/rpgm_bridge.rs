use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmBridgeCheats {
    pub god_mode: bool,
    pub one_hit_kill: bool,
    pub damage_multiplier: f64,
    pub speed_multiplier: f64,
    pub free_shop: bool,
    pub unlimited_items: bool,
}

impl Default for RpgmBridgeCheats {
    fn default() -> Self {
        Self {
            god_mode: false,
            one_hit_kill: false,
            damage_multiplier: 1.0,
            speed_multiplier: 1.0,
            free_shop: false,
            unlimited_items: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmBridgeAction {
    /// Supported kinds:
    /// - "setGold" | "addGold"
    /// - "fullHeal" | "clearStates" | "levelUpParty"
    /// - "setEnemyHp" (value: 1 or 0)
    /// - "setItem" | "addItem" (extra: "item"|"weapon"|"armor", id, value: qty)
    /// - "setActorStat" (id: actorId, extra: "level"|"exp"|"addExp"|"hp"|"mp"|"paramPlus"|"boostParams", value)
    /// - "setSwitch" | "setVariable" (id, value)
    pub kind: String,
    pub value: Option<Value>,
    pub id: Option<usize>,
    #[serde(default)]
    pub extra: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct QueuedAction {
    seq: u64,
    #[serde(skip_serializing)]
    created_unix: i64,
    kind: String,
    value: Option<Value>,
    id: Option<usize>,
    extra: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveActorInfo {
    pub id: usize,
    pub name: String,
    pub level: i64,
    #[serde(default)]
    pub exp: i64,
    pub hp: i64,
    pub mhp: i64,
    pub mp: i64,
    pub mmp: i64,
    #[serde(default)]
    pub atk: i64,
    #[serde(default)]
    pub def: i64,
    #[serde(default)]
    pub mat: i64,
    #[serde(default)]
    pub mdf: i64,
    #[serde(default)]
    pub agi: i64,
    #[serde(default)]
    pub luk: i64,
    #[serde(default)]
    pub param_plus: Vec<i64>,
    #[serde(default)]
    pub state_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveInventoryItem {
    pub id: usize,
    pub name: String,
    pub count: i64,
    #[serde(default)]
    pub price: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveSwitchInfo {
    pub id: usize,
    pub name: String,
    pub value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveVariableInfo {
    pub id: usize,
    pub name: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RpgmLiveTelemetry {
    pub connected: bool,
    pub game_title: String,
    pub engine: String,
    #[serde(default)]
    pub scene_name: String,
    #[serde(default)]
    pub in_title_or_loading: bool,
    #[serde(default)]
    pub last_ack_seq: u64,
    #[serde(default)]
    pub last_action_msg: String,
    pub gold: i64,
    pub map_id: i64,
    #[serde(default)]
    pub in_battle: bool,
    #[serde(default)]
    pub alive_enemies: usize,
    pub party: Vec<LiveActorInfo>,
    #[serde(default)]
    pub items: Vec<LiveInventoryItem>,
    #[serde(default)]
    pub weapons: Vec<LiveInventoryItem>,
    #[serde(default)]
    pub armors: Vec<LiveInventoryItem>,
    #[serde(default)]
    pub switches: Vec<LiveSwitchInfo>,
    #[serde(default)]
    pub variables: Vec<LiveVariableInfo>,
    pub last_seen_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpgmBridgeStatus {
    pub server_port: u16,
    pub cheats: RpgmBridgeCheats,
    pub telemetry: RpgmLiveTelemetry,
    pub pending_actions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeInstallStatus {
    pub installed: bool,
    pub plugin_path: Option<String>,
    pub has_backup: bool,
}

struct BridgeInner {
    port: u16,
    cheats: RpgmBridgeCheats,
    next_seq: u64,
    actions: Vec<QueuedAction>,
    telemetry: RpgmLiveTelemetry,
    last_seen_unix: i64,
}

#[derive(Clone)]
pub struct RpgmBridgeServer {
    inner: Arc<Mutex<BridgeInner>>,
}

impl RpgmBridgeServer {
    pub fn start() -> Self {
        let mut bound_listener: Option<TcpListener> = None;
        let mut bound_port = 41937u16;

        for p in 41937..=41950 {
            if let Ok(l) = TcpListener::bind(("127.0.0.1", p)) {
                bound_port = p;
                bound_listener = Some(l);
                break;
            }
        }

        let inner = Arc::new(Mutex::new(BridgeInner {
            port: bound_port,
            cheats: RpgmBridgeCheats::default(),
            next_seq: 0,
            actions: Vec::new(),
            telemetry: RpgmLiveTelemetry::default(),
            last_seen_unix: 0,
        }));

        if let Some(listener) = bound_listener {
            // Fixed 2-worker thread pool avoids spawning an OS thread per heartbeat
            let (tx, rx) = mpsc::channel::<TcpStream>();
            let rx = Arc::new(Mutex::new(rx));
            for _ in 0..2 {
                let worker_rx = Arc::clone(&rx);
                let worker_shared = Arc::clone(&inner);
                thread::spawn(move || loop {
                    let stream = {
                        let guard = match worker_rx.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        match guard.recv() {
                            Ok(s) => s,
                            Err(_) => break,
                        }
                    };
                    handle_http_client(stream, Arc::clone(&worker_shared));
                });
            }

            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    if tx.send(stream).is_err() {
                        break;
                    }
                }
            });
        }

        Self { inner }
    }

    pub fn port(&self) -> u16 {
        self.inner.lock().map(|g| g.port).unwrap_or(41937)
    }

    pub fn get_status(&self) -> RpgmBridgeStatus {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = Utc::now().timestamp();
        let mut telemetry = guard.telemetry.clone();
        telemetry.connected = guard.last_seen_unix > 0 && (now - guard.last_seen_unix) <= 5;
        RpgmBridgeStatus {
            server_port: guard.port,
            cheats: guard.cheats.clone(),
            telemetry,
            pending_actions: guard.actions.len(),
        }
    }

    pub fn set_cheats(&self, cheats: RpgmBridgeCheats) -> RpgmBridgeCheats {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.cheats = cheats.clone();
        cheats
    }

    pub fn push_action(&self, action: RpgmBridgeAction) {
        if let Ok(mut guard) = self.inner.lock() {
            let now = Utc::now().timestamp();
            guard.next_seq = guard.next_seq.saturating_add(1);
            let seq = guard.next_seq;
            guard.actions.push(QueuedAction {
                seq,
                created_unix: now,
                kind: action.kind,
                value: action.value,
                id: action.id,
                extra: action.extra,
            });
            // Keep queue bounded in case user clicks repeatedly while disconnected
            if guard.actions.len() > 64 {
                let drop_n = guard.actions.len() - 64;
                guard.actions.drain(0..drop_n);
            }
        }
    }
}

fn handle_http_client(mut stream: TcpStream, shared: Arc<Mutex<BridgeInner>>) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(2500)));
    let mut raw = Vec::new();
    let mut chunk = [0u8; 16384];

    let mut content_length: usize = 0;
    let mut header_end: Option<usize> = None;

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = find_subslice(&raw, b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in hdr_str.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_length = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(he) = header_end {
                    if raw.len() >= he + content_length {
                        break;
                    }
                }
                if raw.len() > 10 * 1024 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let req_str = String::from_utf8_lossy(&raw);
    let first_line = req_str.lines().next().unwrap_or("");
    let origin_header = extract_header_value(&req_str, "origin");

    if !is_allowed_bridge_origin(origin_header.as_deref()) {
        let resp = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let allow_origin = origin_header.as_deref().unwrap_or("*");

    if first_line.starts_with("OPTIONS ") {
        let resp = format!(
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: {allow_origin}\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    if first_line.starts_with("POST /heartbeat") {
        let body_bytes = extract_http_body(&raw, header_end, content_length);
        let now = Utc::now().timestamp();
        let mut ack_seq: u64 = 0;

        if let Ok(incoming) = serde_json::from_slice::<RpgmLiveTelemetry>(body_bytes) {
            ack_seq = incoming.last_ack_seq;
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            merge_incoming_telemetry(&mut guard, incoming, now);
        }

        let payload = {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            // Remove only actions explicitly acknowledged by JS (or expired > 20s)
            guard
                .actions
                .retain(|a| a.seq > ack_seq && now.saturating_sub(a.created_unix) <= 20);
            serde_json::json!({
                "cheats": guard.cheats,
                "actions": guard.actions
            })
            .to_string()
        };

        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: {allow_origin}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let ok_body = r#"{"ok":true,"service":"RINIGToolBridge"}"#;
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: {allow_origin}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        ok_body.len(),
        ok_body
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn extract_header_value(req_str: &str, name: &str) -> Option<String> {
    let header_block = req_str.split("\r\n\r\n").next().unwrap_or(req_str);
    for line in header_block.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name) {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Allows NW.js / desktop game origins (`chrome-extension://`, `file://`, `null`, localhost/127.0.0.1,
/// or no Origin header) while rejecting remote public web origins.
fn is_allowed_bridge_origin(origin: Option<&str>) -> bool {
    let Some(raw) = origin else {
        return true;
    };
    let o = raw.trim().to_ascii_lowercase();
    if o.is_empty()
        || o == "null"
        || o.starts_with("chrome-extension://")
        || o.starts_with("file://")
        || o.starts_with("app://")
        || o.starts_with("http://127.0.0.1")
        || o.starts_with("http://localhost")
    {
        return true;
    }
    false
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_http_body<'a>(
    raw: &'a [u8],
    header_end: Option<usize>,
    content_length: usize,
) -> &'a [u8] {
    let Some(he) = header_end else {
        return &[];
    };
    if he >= raw.len() {
        return &[];
    }
    let end = if content_length > 0 {
        he.saturating_add(content_length).min(raw.len())
    } else {
        raw.len()
    };
    &raw[he..end]
}

fn merge_incoming_telemetry(guard: &mut BridgeInner, incoming: RpgmLiveTelemetry, now: i64) {
    // Only preserve previous cached catalogs/switches/variables if the same game is actively heartbeating
    let same_active_game = guard.last_seen_unix > 0
        && (now - guard.last_seen_unix) <= 6
        && guard.telemetry.game_title == incoming.game_title;

    let (prev_items, prev_weapons, prev_armors, prev_switches, prev_vars, prev_msg) =
        if same_active_game {
            (
                std::mem::take(&mut guard.telemetry.items),
                std::mem::take(&mut guard.telemetry.weapons),
                std::mem::take(&mut guard.telemetry.armors),
                std::mem::take(&mut guard.telemetry.switches),
                std::mem::take(&mut guard.telemetry.variables),
                std::mem::take(&mut guard.telemetry.last_action_msg),
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                String::new(),
            )
        };

    guard.telemetry = incoming;
    if same_active_game {
        if guard.telemetry.items.is_empty() && !prev_items.is_empty() {
            guard.telemetry.items = prev_items;
        }
        if guard.telemetry.weapons.is_empty() && !prev_weapons.is_empty() {
            guard.telemetry.weapons = prev_weapons;
        }
        if guard.telemetry.armors.is_empty() && !prev_armors.is_empty() {
            guard.telemetry.armors = prev_armors;
        }
        if guard.telemetry.switches.is_empty() && !prev_switches.is_empty() {
            guard.telemetry.switches = prev_switches;
        }
        if guard.telemetry.variables.is_empty() && !prev_vars.is_empty() {
            guard.telemetry.variables = prev_vars;
        }
        if guard.telemetry.last_action_msg.is_empty() && !prev_msg.is_empty() {
            guard.telemetry.last_action_msg = prev_msg;
        }
    }
    guard.telemetry.connected = true;
    guard.telemetry.last_seen_at = Some(Utc::now().to_rfc3339());
    guard.last_seen_unix = now;
}

// ============================================================================
// Non-Destructive Dual Plugin Injector for RPG Maker MV & MZ
// ============================================================================

const INDEX_HTML_MARKER: &str =
    r#"<script type="text/javascript" src="js/plugins/RINIGToolBridge.js"></script>"#;

fn resolve_rpgm_js_dir(install_dir: &Path) -> Result<PathBuf, String> {
    let candidates = [
        install_dir.join("www").join("js"),
        install_dir.join("js"),
        install_dir.join("bin").join("www").join("js"),
        install_dir.join("bin").join("js"),
    ];
    for js_dir in candidates {
        if js_dir.join("plugins.js").exists() {
            return Ok(js_dir);
        }
    }
    Err(format!(
        "Folder js/plugins.js tidak ditemukan di {}. Pastikan ini game RPG Maker MV atau MZ.",
        install_dir.display()
    ))
}

fn clear_readonly(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

pub fn check_bridge_install_status(install_dir: &Path) -> BridgeInstallStatus {
    let Ok(js_dir) = resolve_rpgm_js_dir(install_dir) else {
        return BridgeInstallStatus {
            installed: false,
            plugin_path: None,
            has_backup: false,
        };
    };
    let plugin_file = js_dir.join("plugins").join("RINIGToolBridge.js");
    let plugins_js = js_dir.join("plugins.js");
    let bak_file = js_dir.join("plugins.js.rinigtool.bak");
    let index_html = js_dir.parent().map(|p| p.join("index.html"));
    let index_bak = js_dir.parent().map(|p| p.join("index.html.rinigtool.bak"));

    let file_exists = plugin_file.exists();
    let in_plugins_js = fs::read_to_string(&plugins_js)
        .map(|s| s.contains("\"RINIGToolBridge\""))
        .unwrap_or(false);
    let in_index_html = index_html
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|s| s.contains("RINIGToolBridge.js"))
        .unwrap_or(false);

    // Must have BOTH the bridge script AND an active loader entry (plugins.js or index.html)
    let installed = file_exists && (in_plugins_js || in_index_html);
    let has_backup = bak_file.exists()
        || index_bak.as_ref().map(|p| p.exists()).unwrap_or(false);

    BridgeInstallStatus {
        installed,
        plugin_path: if installed {
            Some(plugin_file.to_string_lossy().to_string())
        } else {
            None
        },
        has_backup,
    }
}

pub fn install_bridge_plugin(install_dir: &Path, port: u16) -> Result<BridgeInstallStatus, String> {
    let js_dir = resolve_rpgm_js_dir(install_dir)?;
    let plugins_dir = js_dir.join("plugins");
    fs::create_dir_all(&plugins_dir).map_err(|e| e.to_string())?;

    let plugin_file = plugins_dir.join("RINIGToolBridge.js");
    let plugins_js = js_dir.join("plugins.js");
    let bak_file = js_dir.join("plugins.js.rinigtool.bak");

    // 1. Write the latest self-contained, double-load-safe MV+MZ bridge plugin
    let js_source = generate_bridge_plugin_js(port);
    clear_readonly(&plugin_file);
    fs::write(&plugin_file, js_source)
        .map_err(|e| format!("Gagal menulis RINIGToolBridge.js: {e}"))?;

    // 2. Backup & inject into plugins.js
    clear_readonly(&plugins_js);
    if !bak_file.exists() {
        fs::copy(&plugins_js, &bak_file)
            .map_err(|e| format!("Gagal membuat backup plugins.js: {e}"))?;
    }
    let raw_plugins = fs::read_to_string(&plugins_js)
        .map_err(|e| format!("Gagal membaca plugins.js: {e}"))?;
    if !raw_plugins.contains("\"RINIGToolBridge\"") {
        let updated = inject_bridge_into_plugins_js(&raw_plugins)?;
        fs::write(&plugins_js, updated)
            .map_err(|e| format!("Gagal memperbarui plugins.js: {e}"))?;
    }

    // 3. Also inject fallback <script> into index.html (survives games that rewrite plugins.js!)
    if let Some(root_dir) = js_dir.parent() {
        let index_html = root_dir.join("index.html");
        if index_html.is_file() {
            clear_readonly(&index_html);
            let index_bak = root_dir.join("index.html.rinigtool.bak");
            if !index_bak.exists() {
                let _ = fs::copy(&index_html, &index_bak);
            }
            if let Ok(raw_html) = fs::read_to_string(&index_html) {
                if !raw_html.contains("RINIGToolBridge.js") {
                    let updated_html = inject_bridge_into_index_html(&raw_html);
                    let _ = fs::write(&index_html, updated_html);
                }
            }
        }
    }

    Ok(check_bridge_install_status(install_dir))
}

fn inject_bridge_into_plugins_js(raw_plugins: &str) -> Result<String, String> {
    let pos = raw_plugins
        .rfind(']')
        .ok_or("Format plugins.js tidak dikenali (tidak menemukan array $plugins).")?;
    let before_trimmed = raw_plugins[..pos].trim_end();
    let needs_comma = !before_trimmed.ends_with('[') && !before_trimmed.ends_with(',');
    let entry = if needs_comma {
        r#",{"name":"RINIGToolBridge","status":true,"description":"RINIGTool Local Live Cheat Bridge (Non-Destructive)","parameters":{}}"#
    } else {
        r#"{"name":"RINIGToolBridge","status":true,"description":"RINIGTool Local Live Cheat Bridge (Non-Destructive)","parameters":{}}"#
    };
    let mut s = raw_plugins.to_string();
    s.insert_str(pos, entry);
    Ok(s)
}

fn inject_bridge_into_index_html(raw_html: &str) -> String {
    let lower = raw_html.to_lowercase();
    if let Some(pos) = lower.rfind("</body>") {
        let mut s = raw_html.to_string();
        s.insert_str(pos, &format!("        {INDEX_HTML_MARKER}\n    "));
        return s;
    }
    format!("{raw_html}\n{INDEX_HTML_MARKER}\n")
}

pub fn uninstall_bridge_plugin(install_dir: &Path) -> Result<BridgeInstallStatus, String> {
    let js_dir = resolve_rpgm_js_dir(install_dir)?;
    let plugin_file = js_dir.join("plugins").join("RINIGToolBridge.js");
    let plugins_js = js_dir.join("plugins.js");
    let bak_file = js_dir.join("plugins.js.rinigtool.bak");

    if bak_file.exists() {
        clear_readonly(&plugins_js);
        fs::copy(&bak_file, &plugins_js)
            .map_err(|e| format!("Gagal merestore backup plugins.js: {e}"))?;
        let _ = fs::remove_file(&bak_file);
    } else if plugins_js.is_file() {
        // Fallback: strip RINIGToolBridge entry safely if user deleted .rinigtool.bak manually
        if let Ok(raw) = fs::read_to_string(&plugins_js) {
            if raw.contains("\"RINIGToolBridge\"") {
                let cleaned = strip_bridge_from_plugins_js(&raw);
                clear_readonly(&plugins_js);
                let _ = fs::write(&plugins_js, cleaned);
            }
        }
    }

    if let Some(root_dir) = js_dir.parent() {
        let index_html = root_dir.join("index.html");
        let index_bak = root_dir.join("index.html.rinigtool.bak");
        if index_bak.exists() {
            clear_readonly(&index_html);
            let _ = fs::copy(&index_bak, &index_html);
            let _ = fs::remove_file(&index_bak);
        } else if index_html.is_file() {
            if let Ok(raw) = fs::read_to_string(&index_html) {
                if raw.contains("RINIGToolBridge.js") {
                    let cleaned = raw.replace(INDEX_HTML_MARKER, "");
                    clear_readonly(&index_html);
                    let _ = fs::write(&index_html, cleaned);
                }
            }
        }
    }

    if plugin_file.exists() {
        let _ = fs::remove_file(&plugin_file);
    }

    Ok(check_bridge_install_status(install_dir))
}

fn strip_bridge_from_plugins_js(raw_plugins: &str) -> String {
    const ENTRY_WITH_COMMA: &str =
        r#",{"name":"RINIGToolBridge","status":true,"description":"RINIGTool Local Live Cheat Bridge (Non-Destructive)","parameters":{}}"#;
    const ENTRY_PLAIN: &str =
        r#"{"name":"RINIGToolBridge","status":true,"description":"RINIGTool Local Live Cheat Bridge (Non-Destructive)","parameters":{}}"#;
    let s = raw_plugins
        .replace(ENTRY_WITH_COMMA, "")
        .replace(ENTRY_PLAIN, "");
    // Clean up any accidental double comma or trailing comma before ]
    s.replace(",,", ",").replace("[,", "[").replace(",]", "]")
}

fn generate_bridge_plugin_js(port: u16) -> String {
    format!(
        r#"/*:
 * @plugindesc RINIGTool v1.0.1 Local Live Cheat Bridge (MV & MZ — Zero-Stutter 60FPS + QJ-MPMZ Compatible)
 * @author RINIGTool
 */
(function() {{
  "use strict";
  if (window.__RINIGTOOL_BRIDGE_LOADED__) return;
  window.__RINIGTOOL_BRIDGE_LOADED__ = true;

  var PRIMARY_PORT = {port};
  var CANDIDATE_PORTS = [PRIMARY_PORT, 41937, 41938, 41939, 41940, 41941, 41942];
  var activePortIdx = 0;
  var consecutiveFails = 0;

  var state = {{
    godMode: false,
    oneHitKill: false,
    damageMultiplier: 1,
    speedMultiplier: 1,
    freeShop: false,
    unlimitedItems: false
  }};

  var tickCount = 0;
  var forceBagSync = true;
  var forceMetaSync = false;
  var lastBagCount = 0;
  var lastMetaCount = 0;
  var lastSyncedMapId = -1;
  var lastProcessedSeq = 0;
  var lastActionMsg = "";
  var inFlight = false;
  var bypassUnlimited = false;
  var hooksInstalled = false;
  var lateHooksDone = false;

  function activeUrl() {{
    return "http://127.0.0.1:" + CANDIDATE_PORTS[activePortIdx] + "/heartbeat";
  }}

  function installHooks(forceRehook) {{
    if (typeof Game_Party === "undefined" || typeof Game_Battler === "undefined" || typeof SceneManager === "undefined") {{
      return false;
    }}
    if (hooksInstalled && !forceRehook) return true;
    hooksInstalled = true;

    // 1. God Mode & 1-Hit Kill / Damage Multiplier (Turn-Based + Action-RPG / Map Projectile!)
    if (typeof Game_Action !== "undefined" && Game_Action.prototype.makeDamageValue && !Game_Action.prototype.makeDamageValue.__rinig) {{
      var _makeDmg = Game_Action.prototype.makeDamageValue;
      Game_Action.prototype.makeDamageValue = function(target, critical) {{
        var value = _makeDmg.call(this, target, critical);
        if (state.godMode && target && target.isActor && target.isActor() && value > 0) {{
          return 0;
        }}
        if (target && target.isEnemy && target.isEnemy() && value > 0) {{
          if (state.oneHitKill) return Math.max(value, target.hp + 999999);
          if (state.damageMultiplier > 1) return Math.floor(value * state.damageMultiplier);
        }}
        return value;
      }};
      Game_Action.prototype.makeDamageValue.__rinig = true;
    }}

    if (Game_Battler.prototype.gainHp && !Game_Battler.prototype.gainHp.__rinig) {{
      var _gainHp = Game_Battler.prototype.gainHp;
      Game_Battler.prototype.gainHp = function(value) {{
        if (state.godMode && this.isActor && this.isActor() && value < 0) {{
          value = 0;
        }}
        if (this.isEnemy && this.isEnemy() && value < 0) {{
          if (state.oneHitKill) value = -(Math.abs(value) + (this.hp || 0) + 999999);
          else if (state.damageMultiplier > 1) value = Math.floor(value * state.damageMultiplier);
        }}
        _gainHp.call(this, value);
      }};
      Game_Battler.prototype.gainHp.__rinig = true;
    }}

    if (typeof Game_BattlerBase !== "undefined" && Game_BattlerBase.prototype.setHp && !Game_BattlerBase.prototype.setHp.__rinig) {{
      var _setHp = Game_BattlerBase.prototype.setHp;
      Game_BattlerBase.prototype.setHp = function(hp) {{
        if (state.godMode && this.isActor && this.isActor() && typeof this._hp === "number" && hp < this._hp) {{
          hp = Math.max(1, this._hp);
        }}
        _setHp.call(this, hp);
      }};
      Game_BattlerBase.prototype.setHp.__rinig = true;
    }}

    // 2. Game Speed Multiplier (MV & MZ compatible — zero-overhead fast path at 1x)
    if (SceneManager.updateScene && !SceneManager.updateScene.__rinig) {{
      var _updateScene = SceneManager.updateScene;
      SceneManager.updateScene = function() {{
        // Re-verify late hooks once Scene_Map starts (after all plugins load!)
        if (!lateHooksDone && SceneManager._scene && typeof Scene_Map !== "undefined" && SceneManager._scene instanceof Scene_Map) {{
          lateHooksDone = true;
          installHooks(true);
        }}
        if (state.speedMultiplier <= 1) {{
          return _updateScene.call(this);
        }}
        var mult = Math.min(8, Math.floor(state.speedMultiplier));
        for (var i = 0; i < mult; i++) {{
          _updateScene.call(this);
        }}
      }};
      SceneManager.updateScene.__rinig = true;
    }}

    // 3. Free Shop (0 Gold cost)
    if (typeof Window_ShopBuy !== "undefined" && Window_ShopBuy.prototype.price && !Window_ShopBuy.prototype.price.__rinig) {{
      var _price = Window_ShopBuy.prototype.price;
      Window_ShopBuy.prototype.price = function(item) {{
        if (state.freeShop) return 0;
        return _price.call(this, item);
      }};
      Window_ShopBuy.prototype.price.__rinig = true;
    }}

    // 4. Unlimited Items (do not decrease on consume, unless RINIGTool itself is setting count to 0)
    if (Game_Party.prototype.loseItem && !Game_Party.prototype.loseItem.__rinig) {{
      var _loseItem = Game_Party.prototype.loseItem;
      Game_Party.prototype.loseItem = function(item, amount, includeEquip) {{
        if (state.unlimitedItems && !bypassUnlimited && amount > 0) return;
        _loseItem.call(this, item, amount, includeEquip);
      }};
      Game_Party.prototype.loseItem.__rinig = true;
    }}

    // 5. QJ-MapProjectileMZ / QJ-MPMZLib Action-RPG Combat Pipeline Support
    if (typeof QJ !== "undefined" && QJ && QJ.MPMZ) {{
      // 5a. Damage Multiplier & 1-Hit Kill via QJ.MPMZ.DP ('multiply' phase)
      if (QJ.MPMZ.DP && typeof QJ.MPMZ.DP.on === "function" && !QJ.MPMZ.DP.__rinigDpHooked) {{
        QJ.MPMZ.DP.__rinigDpHooked = true;
        QJ.MPMZ.DP.on("multiply", {{
          order: 99999,
          name: "RINIGTool_DamageMultiplier",
          fn: function(c, seg) {{
            if (!seg || typeof seg.value !== "number" || seg.value <= 0) return;
            if (state.oneHitKill) {{
              seg.value = Math.max(seg.value, Number(c.hpBefore || 0) + Number(c.def || 0) + Number(c.mdf || 0) + 999999);
            }} else if (state.damageMultiplier > 1) {{
              seg.value = Math.floor(seg.value * state.damageMultiplier);
            }}
          }}
        }});
      }} else if (QJ.MPMZ.tl) {{
        // Fallback for older QJ-MPMZ games without DP.on
        if (typeof QJ.MPMZ.tl.ex_toEnemyAttack === "function" && !QJ.MPMZ.tl.ex_toEnemyAttack.__rinig) {{
          var _exToEnemy = QJ.MPMZ.tl.ex_toEnemyAttack;
          QJ.MPMZ.tl.ex_toEnemyAttack = function(damage, attackData, args) {{
            if (typeof damage === "number" && damage > 0) {{
              if (state.oneHitKill) damage = Math.max(damage, 999999);
              else if (state.damageMultiplier > 1) damage = Math.floor(damage * state.damageMultiplier);
            }}
            return _exToEnemy.call(this, damage, attackData, args);
          }};
          QJ.MPMZ.tl.ex_toEnemyAttack.__rinig = true;
        }}
        if (typeof QJ.MPMZ.tl.ex_damageEnemy === "function" && !QJ.MPMZ.tl.ex_damageEnemy.__rinig) {{
          var _exDmgEnemy = QJ.MPMZ.tl.ex_damageEnemy;
          QJ.MPMZ.tl.ex_damageEnemy = function(target, damage, attackData) {{
            if (typeof damage === "number" && damage > 0) {{
              if (state.oneHitKill) damage = Math.max(damage, 999999);
              else if (state.damageMultiplier > 1) damage = Math.floor(damage * state.damageMultiplier);
            }}
            return _exDmgEnemy.call(this, target, damage, attackData);
          }};
          QJ.MPMZ.tl.ex_damageEnemy.__rinig = true;
        }}
      }}

      // 5b. God Mode for QJ-MPMZ player hit checks
      if (QJ.MPMZ.tl) {{
        if (typeof QJ.MPMZ.tl.ex_isPlayerMuteki === "function" && !QJ.MPMZ.tl.ex_isPlayerMuteki.__rinig) {{
          var _isMuteki = QJ.MPMZ.tl.ex_isPlayerMuteki;
          QJ.MPMZ.tl.ex_isPlayerMuteki = function() {{
            if (state.godMode) return true;
            return _isMuteki.apply(this, arguments);
          }};
          QJ.MPMZ.tl.ex_isPlayerMuteki.__rinig = true;
        }}
        if (typeof QJ.MPMZ.tl.ex_playerDamageCheck === "function" && !QJ.MPMZ.tl.ex_playerDamageCheck.__rinig) {{
          var _pDmgCheck = QJ.MPMZ.tl.ex_playerDamageCheck;
          QJ.MPMZ.tl.ex_playerDamageCheck = function() {{
            if (state.godMode) return;
            return _pDmgCheck.apply(this, arguments);
          }};
          QJ.MPMZ.tl.ex_playerDamageCheck.__rinig = true;
        }}
      }}
    }}

    return true;
  }}

  function refreshActiveSceneWindows() {{
    try {{
      if (typeof $gameMap !== "undefined" && $gameMap && $gameMap.requestRefresh) {{
        $gameMap.requestRefresh();
      }}
      var sc = (typeof SceneManager !== "undefined") ? SceneManager._scene : null;
      if (!sc) return;
      var winNames = ["_goldWindow", "_statusWindow", "_itemWindow", "_buyWindow", "_sellWindow", "_equipWindow", "_slotWindow", "_actorWindow"];
      for (var i = 0; i < winNames.length; i++) {{
        var w = sc[winNames[i]];
        if (w && typeof w.refresh === "function") {{
          try {{ w.refresh(); }} catch (_e) {{}}
        }}
      }}
      if (sc._windowLayer && Array.isArray(sc._windowLayer.children)) {{
        for (var j = 0; j < sc._windowLayer.children.length; j++) {{
          var child = sc._windowLayer.children[j];
          if (child && typeof child.refresh === "function") {{
            try {{ child.refresh(); }} catch (_e2) {{}}
          }}
        }}
      }}
    }} catch (_e) {{}}
  }}

  function lookupDatabaseItem(bagKind, id) {{
    var arr = null;
    if (bagKind === "weapon" && typeof $dataWeapons !== "undefined") arr = $dataWeapons;
    else if (bagKind === "armor" && typeof $dataArmors !== "undefined") arr = $dataArmors;
    else if (typeof $dataItems !== "undefined") arr = $dataItems;
    if (!Array.isArray(arr)) return null;
    if (arr[id] && (arr[id].id === id || arr[id].name)) return arr[id];
    for (var i = 1; i < arr.length; i++) {{
      if (arr[i] && arr[i].id === id) return arr[i];
    }}
    return null;
  }}

  function safeItemCount(item, directContainer) {{
    try {{
      if (!$gameParty || !item) return 0;
      // Fast O(1) path for standard items (avoids heavy YEP_ItemCore scans on 1000+ items!)
      if (directContainer && !isIndependentItem(item)) {{
        return Number(directContainer[item.id] || 0);
      }}
      var n = $gameParty.numItems(item);
      if ((!n || n === 0) && typeof $gameParty.numIndependentItems === "function") {{
        n = $gameParty.numIndependentItems(item);
      }}
      return Number(n || 0);
    }} catch (_e) {{
      return 0;
    }}
  }}

  function isIndependentItem(item) {{
    try {{
      return typeof DataManager !== "undefined" && typeof DataManager.isIndependent === "function" && DataManager.isIndependent(item);
    }} catch (_e) {{
      return false;
    }}
  }}

  function applyActions(actions) {{
    if (!Array.isArray(actions) || actions.length === 0) return false;
    var ranAny = false;
    for (var i = 0; i < actions.length; i++) {{
      var act = actions[i];
      var seq = Number(act.seq || 0);
      if (seq > 0 && seq <= lastProcessedSeq) continue;
      if (seq > lastProcessedSeq) lastProcessedSeq = seq;
      ranAny = true;

      try {{
        if (act.kind === "setGold") {{
          if (!$gameParty) {{ lastActionMsg = "ERR: $gameParty belum siap (Load Save dulu)"; continue; }}
          var targetGold = Math.max(0, Math.floor(Number(act.value || 0)));
          var diff = targetGold - $gameParty.gold();
          try {{ $gameParty.gainGold(diff); }} catch (_eg) {{}}
          if ($gameParty.gold() !== targetGold) {{
            $gameParty._gold = targetGold;
          }}
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Gold -> " + $gameParty.gold().toLocaleString() + " G";
        }} else if (act.kind === "addGold") {{
          if (!$gameParty) {{ lastActionMsg = "ERR: $gameParty belum siap"; continue; }}
          var addG = Math.floor(Number(act.value || 0));
          var beforeG = $gameParty.gold();
          try {{ $gameParty.gainGold(addG); }} catch (_eg2) {{}}
          if ($gameParty.gold() === beforeG && addG !== 0) {{
            $gameParty._gold = Math.max(0, beforeG + addG);
          }}
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Gold -> " + $gameParty.gold().toLocaleString() + " G";
        }} else if (act.kind === "fullHeal" && $gameParty) {{
          $gameParty.members().forEach(function(a) {{ a.recoverAll(); }});
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Full Heal semua anggota party";
        }} else if (act.kind === "clearStates" && $gameParty) {{
          $gameParty.members().forEach(function(a) {{
            if (a.hp <= 0) a.setHp(1);
            a.clearStates();
            a.refresh();
          }});
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Semua status/debuff dibersihkan";
        }} else if (act.kind === "levelUpParty" && $gameParty) {{
          var lvls = Math.max(1, Number(act.value || 1));
          $gameParty.members().forEach(function(a) {{
            for (var k = 0; k < lvls; k++) a.levelUp();
            a.recoverAll();
          }});
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Party Level +" + lvls;
        }} else if (act.kind === "setEnemyHp") {{
          var targetHp = Math.max(0, Number(act.value || 0));
          var affected = 0;
          if (typeof $gameTroop !== "undefined" && $gameTroop && $gameTroop.aliveMembers().length > 0) {{
            var enemies = $gameTroop.aliveMembers();
            enemies.forEach(function(enemy) {{
              enemy.setHp(targetHp);
              if (targetHp === 0) enemy.performCollapse();
              affected += 1;
            }});
          }}
          // Also support Action-RPG map enemies using $gameSelfVariables 'HP' (QJ-MPMZ)
          if (affected === 0 && typeof $gameMap !== "undefined" && $gameMap && typeof $gameSelfVariables !== "undefined" && $gameSelfVariables) {{
            var mapIdCur = $gameMap.mapId();
            var evs = $gameMap.events();
            for (var ei = 0; ei < evs.length; ei++) {{
              var ev = evs[ei];
              if (!ev) continue;
              var curHp = Number($gameSelfVariables.value([mapIdCur, ev._eventId, "HP"]) || 0);
              if (curHp > 0) {{
                $gameSelfVariables.setValue([mapIdCur, ev._eventId, "HP"], targetHp);
                if (targetHp === 0 && typeof $gameSelfSwitches !== "undefined" && $gameSelfSwitches) {{
                  $gameSelfSwitches.setValue([mapIdCur, ev._eventId, "D"], true);
                }}
                if (typeof ev.showHpBar === "function") {{ try {{ ev.showHpBar(); }} catch (_eh) {{}} }}
                affected += 1;
              }}
            }}
          }}
          lastActionMsg = "OK: " + affected + " musuh HP -> " + targetHp;
        }} else if ((act.kind === "addItem" || act.kind === "setItem") && act.id) {{
          if (!$gameParty) {{ lastActionMsg = "ERR: $gameParty belum siap (Load Save dulu)"; continue; }}
          var bagKind = act.extra || "item";
          var dbItem = lookupDatabaseItem(bagKind, Number(act.id));
          if (!dbItem) {{
            lastActionMsg = "ERR: Item #" + act.id + " (" + bagKind + ") tidak ditemukan di database";
            continue;
          }}
          var beforeCnt = safeItemCount(dbItem);
          if (act.kind === "addItem") {{
            var amt = Math.floor(Number(act.value || 1));
            try {{ $gameParty.gainItem(dbItem, amt, false); }} catch (_ei) {{}}
            var afterCnt = safeItemCount(dbItem);
            // Direct container fallback if custom plugin blocked or clamped non-independent item
            if (afterCnt === beforeCnt && amt > 0 && !isIndependentItem(dbItem)) {{
              var cont = $gameParty.itemContainer ? $gameParty.itemContainer(dbItem) : null;
              if (cont) {{
                cont[dbItem.id] = Math.max(0, Number(cont[dbItem.id] || 0) + amt);
                afterCnt = safeItemCount(dbItem);
              }}
            }}
            lastActionMsg = "OK: +" + amt + " " + dbItem.name + " (total: " + afterCnt + ")";
          }} else {{
            var desired = Math.max(0, Math.floor(Number(act.value || 0)));
            var delta = desired - beforeCnt;
            if (delta > 0) {{
              $gameParty.gainItem(dbItem, delta, false);
            }} else if (delta < 0) {{
              bypassUnlimited = true;
              try {{ $gameParty.loseItem(dbItem, -delta, false); }} finally {{ bypassUnlimited = false; }}
            }}
            var finalCnt = safeItemCount(dbItem);
            if (finalCnt !== desired && !isIndependentItem(dbItem)) {{
              var cont2 = $gameParty.itemContainer ? $gameParty.itemContainer(dbItem) : null;
              if (cont2) {{
                if (desired <= 0) delete cont2[dbItem.id];
                else cont2[dbItem.id] = desired;
                finalCnt = safeItemCount(dbItem);
              }}
            }}
            lastActionMsg = "OK: " + dbItem.name + " -> " + finalCnt;
          }}
          forceBagSync = true;
          refreshActiveSceneWindows();
        }} else if (act.kind === "setActorStat" && $gameActors && act.id) {{
          var actor = $gameActors.actor(Number(act.id));
          if (actor) {{
            var field = act.extra || "";
            if (field === "level") {{
              actor.changeLevel(Math.max(1, Number(act.value || 1)), false);
            }} else if (field === "exp") {{
              actor.changeExp(Math.max(0, Number(act.value || 0)), false);
            }} else if (field === "addExp") {{
              var curExp = actor.currentExp ? actor.currentExp() : 0;
              actor.changeExp(Math.max(0, curExp + Number(act.value || 0)), false);
            }} else if (field === "hp") {{
              actor.setHp(Math.max(0, Number(act.value || 0)));
            }} else if (field === "mp") {{
              actor.setMp(Math.max(0, Number(act.value || 0)));
            }} else if (field === "paramPlus" && Array.isArray(act.value) && Array.isArray(actor._paramPlus)) {{
              for (var pIdx = 0; pIdx < 8; pIdx++) {{
                if (typeof act.value[pIdx] === "number") {{
                  actor._paramPlus[pIdx] = Math.trunc(act.value[pIdx]);
                }}
              }}
              actor.refresh();
            }} else if (field === "boostParams") {{
              var boostAmt = Number(act.value || 100);
              for (var bIdx = 0; bIdx < 8; bIdx++) {{
                actor.addParam(bIdx, boostAmt);
              }}
              actor.recoverAll();
            }}
            refreshActiveSceneWindows();
            lastActionMsg = "OK: " + actor.name() + " (" + field + ") diperbarui";
          }}
        }} else if (act.kind === "setSwitch" && $gameSwitches && act.id) {{
          $gameSwitches.setValue(Number(act.id), Boolean(act.value));
          forceMetaSync = true;
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Switch #" + act.id + " -> " + (act.value ? "ON" : "OFF");
        }} else if (act.kind === "setVariable" && $gameVariables && act.id) {{
          $gameVariables.setValue(Number(act.id), act.value);
          forceMetaSync = true;
          refreshActiveSceneWindows();
          lastActionMsg = "OK: Variable #" + act.id + " -> " + String(act.value);
        }} else if (act.kind === "refreshCatalog") {{
          forceBagSync = true;
          forceMetaSync = true;
          lastActionMsg = "OK: Katalog & Switch/Var disinkronkan";
        }}
      }} catch (err) {{
        lastActionMsg = "ERR (" + act.kind + "): " + (err && err.message ? err.message : String(err));
      }}
    }}
    return ranAny;
  }}

  function collectBag(dbArr, directContainer) {{
    var list = [];
    if (!Array.isArray(dbArr) || !$gameParty) return list;
    var limit = Math.min(dbArr.length, 2500);
    for (var i = 1; i < limit; i++) {{
      try {{
        var item = dbArr[i];
        if (!item || !item.name) continue;
        var nm = String(item.name);
        if (!nm.trim()) continue;
        // Skip YEP_ItemCore dynamic clone entries (baseItemId !== undefined) so catalog stays clean
        if (item.baseItemId) continue;
        list.push({{
          id: Number(item.id || i),
          name: nm,
          count: safeItemCount(item, directContainer),
          price: Number(item.price || 0)
        }});
      }} catch (_e) {{}}
    }}
    return list;
  }}

  function collectTelemetry() {{
    tickCount += 1;
    var title = document.title || "RPG Maker";
    try {{
      if (typeof $dataSystem !== "undefined" && $dataSystem && $dataSystem.gameTitle) {{
        title = String($dataSystem.gameTitle);
      }}
    }} catch (_e) {{}}

    var engine = (typeof Utils !== "undefined" && Utils.RPGMAKER_NAME)
      ? ("RPG Maker " + Utils.RPGMAKER_NAME)
      : "RPG Maker";

    var sceneName = "";
    var inTitleOrLoading = false;
    try {{
      var sc = (typeof SceneManager !== "undefined") ? SceneManager._scene : null;
      if (sc && sc.constructor && sc.constructor.name) {{
        sceneName = String(sc.constructor.name);
      }}
      if (!sc || sceneName === "Scene_Boot" || sceneName === "Scene_Title") {{
        inTitleOrLoading = true;
      }}
    }} catch (_e) {{}}

    var gold = 0;
    try {{ if (typeof $gameParty !== "undefined" && $gameParty) gold = Number($gameParty.gold() || 0); }} catch (_e) {{}}

    var mapId = 0;
    try {{ if (typeof $gameMap !== "undefined" && $gameMap) mapId = Number($gameMap.mapId() || 0); }} catch (_e) {{}}

    // Trigger clean staggered sync once after entering actual gameplay from title/load
    if (!inTitleOrLoading && mapId > 0 && lastSyncedMapId === -1) {{
      lastSyncedMapId = mapId;
      forceBagSync = true;
      forceMetaSync = true;
    }}

    var inBattle = false;
    var aliveEnemies = 0;
    try {{
      inBattle = Boolean(typeof $gameParty !== "undefined" && $gameParty && $gameParty.inBattle && $gameParty.inBattle());
      if (inBattle && typeof $gameTroop !== "undefined" && $gameTroop) {{
        aliveEnemies = $gameTroop.aliveMembers().length;
      }}
    }} catch (_e) {{}}

    var party = [];
    try {{
      if (typeof $gameParty !== "undefined" && $gameParty && $gameParty.members) {{
        var members = $gameParty.members();
        for (var m = 0; m < members.length; m++) {{
          try {{
            var a = members[m];
            if (!a) continue;
            var pplus = Array.isArray(a._paramPlus) ? a._paramPlus.slice(0, 8) : [0,0,0,0,0,0,0,0];
            party.push({{
              id: Number(a.actorId ? a.actorId() : (m + 1)),
              name: String(a.name ? a.name() : ("Actor #" + (m + 1))),
              level: Number(a.level || 1),
              exp: Number(a.currentExp ? a.currentExp() : 0),
              hp: Number(a.hp || 0),
              mhp: Number(a.mhp || 0),
              mp: Number(a.mp || 0),
              mmp: Number(a.mmp || 0),
              atk: Number(a.atk || 0),
              def: Number(a.def || 0),
              mat: Number(a.mat || 0),
              mdf: Number(a.mdf || 0),
              agi: Number(a.agi || 0),
              luk: Number(a.luk || 0),
              paramPlus: pplus,
              stateCount: Array.isArray(a._states) ? a._states.length : 0
            }});
          }} catch (_ea) {{}}
        }}
      }}
    }} catch (_e) {{}}

    // Zero-stutter sync: only send heavy bags/switches on first load, after edits, on manual Refresh,
    // or very gently every ~45s — and NEVER both bags + switches on the same frame!
    var sendBags = !inTitleOrLoading && (forceBagSync || lastBagCount === 0 || tickCount % 70 === 0);
    var items = [];
    var weapons = [];
    var armors = [];
    if (sendBags) {{
      try {{ if (typeof $dataItems !== "undefined") items = collectBag($dataItems, $gameParty && $gameParty._items); }} catch (_e) {{}}
      try {{ if (typeof $dataWeapons !== "undefined") weapons = collectBag($dataWeapons, $gameParty && $gameParty._weapons); }} catch (_e) {{}}
      try {{ if (typeof $dataArmors !== "undefined") armors = collectBag($dataArmors, $gameParty && $gameParty._armors); }} catch (_e) {{}}
      lastBagCount = items.length + weapons.length + armors.length;
      if (lastBagCount > 0) forceBagSync = false;
    }}

    var sendMeta = !inTitleOrLoading && !sendBags && (forceMetaSync || lastMetaCount === 0 || tickCount % 70 === 35);
    var switches = [];
    var variables = [];
    if (sendMeta) {{
      try {{
        if (typeof $gameSwitches !== "undefined" && $gameSwitches && typeof $dataSystem !== "undefined" && $dataSystem && Array.isArray($dataSystem.switches)) {{
          var swMax = Math.min($dataSystem.switches.length, 1500);
          for (var s = 1; s < swMax; s++) {{
            var sName = $dataSystem.switches[s] || "";
            var sVal = Boolean($gameSwitches.value(s));
            if (sName || sVal || s <= 30) {{
              switches.push({{ id: s, name: sName || ("Switch #" + s), value: sVal }});
            }}
          }}
        }}
      }} catch (_e) {{}}

      try {{
        if (typeof $gameVariables !== "undefined" && $gameVariables && typeof $dataSystem !== "undefined" && $dataSystem && Array.isArray($dataSystem.variables)) {{
          var vMax = Math.min($dataSystem.variables.length, 1500);
          for (var v = 1; v < vMax; v++) {{
            var vName = $dataSystem.variables[v] || "";
            var vVal = $gameVariables.value(v);
            if (vName || (vVal !== 0 && vVal !== null && vVal !== undefined) || v <= 30) {{
              variables.push({{ id: v, name: vName || ("Variable #" + v), value: vVal }});
            }}
          }}
        }}
      }} catch (_e) {{}}

      lastMetaCount = switches.length + variables.length;
      if (lastMetaCount > 0) forceMetaSync = false;
    }}

    return {{
      connected: true,
      gameTitle: title,
      engine: engine,
      sceneName: sceneName,
      inTitleOrLoading: inTitleOrLoading,
      lastAckSeq: lastProcessedSeq,
      lastActionMsg: lastActionMsg,
      gold: gold,
      mapId: mapId,
      inBattle: inBattle,
      aliveEnemies: aliveEnemies,
      party: party,
      items: items,
      weapons: weapons,
      armors: armors,
      switches: switches,
      variables: variables
    }};
  }}

  function sendHeartbeat() {{
    if (inFlight) return;
    if (!hooksInstalled) installHooks(false);
    inFlight = true;
    try {{
      var xhr = new XMLHttpRequest();
      xhr.open("POST", activeUrl(), true);
      xhr.setRequestHeader("Content-Type", "application/json");
      xhr.timeout = 3500;
      xhr.onload = function() {{
        inFlight = false;
        if (xhr.status === 200) {{
          consecutiveFails = 0;
          try {{
            var data = JSON.parse(xhr.responseText);
            if (data.cheats) state = data.cheats;
            if (data.actions && data.actions.length > 0) {{
              var ran = applyActions(data.actions);
              if (ran) {{
                // Immediately send ACK + refreshed Gold/Items/Stats back to RINIGTool!
                setTimeout(sendHeartbeat, 120);
              }}
            }}
          }} catch (_e) {{}}
        }}
      }};
      xhr.onerror = xhr.ontimeout = function() {{
        inFlight = false;
        consecutiveFails += 1;
        if (consecutiveFails >= 2) {{
          activePortIdx = (activePortIdx + 1) % CANDIDATE_PORTS.length;
          consecutiveFails = 0;
        }}
      }};
      xhr.send(JSON.stringify(collectTelemetry()));
    }} catch (_e) {{
      inFlight = false;
    }}
  }}

  // Try installing hooks immediately and keep ultra-light polling every 650ms (non-overlapping)
  installHooks(false);
  setInterval(sendHeartbeat, 650);
}})();
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inject_plugins_js_handles_empty_populated_and_trailing_comma() {
        let empty = "var $plugins =\n[\n];";
        let res1 = inject_bridge_into_plugins_js(empty).unwrap();
        assert!(!res1.contains("[,"));
        assert!(res1.contains("\"RINIGToolBridge\""));

        let populated = r#"var $plugins = [{"name":"Foo","status":true,"description":"","parameters":{}}];"#;
        let res2 = inject_bridge_into_plugins_js(populated).unwrap();
        assert!(res2.contains(r#"}},{"name":"RINIGToolBridge""#));

        let trailing = r#"var $plugins = [{"name":"Foo","status":true,"description":"","parameters":{}},];"#;
        let res3 = inject_bridge_into_plugins_js(trailing).unwrap();
        assert!(!res3.contains(",,"));
        assert!(res3.contains("\"RINIGToolBridge\""));

        let html = "<html><body><script src=\"js/main.js\"></script></body></html>";
        let patched_html = inject_bridge_into_index_html(html);
        assert!(patched_html.contains("RINIGToolBridge.js"));
        assert!(patched_html.contains("</body>"));
    }

    #[test]
    fn telemetry_deserializes_live_items_stats_and_battle() {
        let raw = r#"{
            "connected": true,
            "gameTitle": "Test RPG",
            "engine": "RPG Maker MV",
            "sceneName": "Scene_Battle",
            "inTitleOrLoading": false,
            "lastAckSeq": 7,
            "lastActionMsg": "OK: Gold -> 4,200 G",
            "gold": 4200,
            "mapId": 5,
            "inBattle": true,
            "aliveEnemies": 2,
            "party": [{"id":1,"name":"Hero","level":10,"exp":5500,"hp":300,"mhp":400,"mp":50,"mmp":100,"atk":45,"def":30,"mat":20,"mdf":20,"agi":25,"luk":15,"paramPlus":[0,0,10,0,0,0,0,0],"stateCount":1}],
            "items": [{"id":1,"name":"Potion","count":5,"price":50}],
            "weapons": [{"id":1,"name":"Iron Sword","count":1,"price":200}],
            "armors": [{"id":1,"name":"Cloth Armor","count":1,"price":150}],
            "switches": [],
            "variables": []
        }"#;
        let parsed: RpgmLiveTelemetry = serde_json::from_str(raw).expect("parse telemetry");
        assert_eq!(parsed.gold, 4200);
        assert!(parsed.in_battle);
        assert_eq!(parsed.alive_enemies, 2);
        assert_eq!(parsed.last_ack_seq, 7);
        assert_eq!(parsed.scene_name, "Scene_Battle");
        assert_eq!(parsed.items[0].name, "Potion");
        assert_eq!(parsed.party[0].exp, 5500);
        assert_eq!(parsed.party[0].state_count, 1);
    }

    #[test]
    fn merge_telemetry_resets_catalog_across_games_and_preserves_same_game() {
        let mut inner = BridgeInner {
            port: 41937,
            cheats: RpgmBridgeCheats::default(),
            next_seq: 0,
            actions: Vec::new(),
            telemetry: RpgmLiveTelemetry::default(),
            last_seen_unix: 0,
        };

        let first = RpgmLiveTelemetry {
            game_title: "Game A".to_string(),
            items: vec![LiveInventoryItem {
                id: 1,
                name: "Potion".to_string(),
                count: 3,
                price: 50,
            }],
            ..Default::default()
        };
        merge_incoming_telemetry(&mut inner, first, 100);
        assert_eq!(inner.telemetry.items.len(), 1);

        // Lighter heartbeat from same game within 6s keeps catalog
        let light_same = RpgmLiveTelemetry {
            game_title: "Game A".to_string(),
            ..Default::default()
        };
        merge_incoming_telemetry(&mut inner, light_same, 102);
        assert_eq!(inner.telemetry.items.len(), 1);

        // Switching to a different game clears old catalog immediately
        let other_game = RpgmLiveTelemetry {
            game_title: "Game B".to_string(),
            ..Default::default()
        };
        merge_incoming_telemetry(&mut inner, other_game, 103);
        assert!(inner.telemetry.items.is_empty());
    }

    #[test]
    fn extract_http_body_respects_content_length() {
        let req = b"POST /heartbeat HTTP/1.1\r\nContent-Length: 10\r\n\r\n{\"a\":1234}TRAILING";
        let he = find_subslice(req, b"\r\n\r\n").unwrap() + 4;
        let body = extract_http_body(req, Some(he), 10);
        assert_eq!(body, br#"{"a":1234}"#);
    }

    #[test]
    fn bridge_origin_filter_allows_local_and_blocks_public_web() {
        assert!(is_allowed_bridge_origin(None));
        assert!(is_allowed_bridge_origin(Some("chrome-extension://abcdef")));
        assert!(is_allowed_bridge_origin(Some("file://")));
        assert!(is_allowed_bridge_origin(Some("null")));
        assert!(is_allowed_bridge_origin(Some("http://127.0.0.1:41937")));
        assert!(!is_allowed_bridge_origin(Some("https://evil.example.com")));
        assert!(!is_allowed_bridge_origin(Some("http://attacker.test")));
    }

    #[test]
    fn strip_bridge_from_plugins_js_handles_missing_backup() {
        let orig = "var $plugins = [\n{\"name\":\"Core\",\"status\":true}\n];";
        let injected = inject_bridge_into_plugins_js(orig).unwrap();
        assert!(injected.contains("\"RINIGToolBridge\""));
        let stripped = strip_bridge_from_plugins_js(&injected);
        assert!(!stripped.contains("RINIGToolBridge"));
        assert!(stripped.contains("\"Core\""));
        assert!(!stripped.contains(",,"));
    }
}
