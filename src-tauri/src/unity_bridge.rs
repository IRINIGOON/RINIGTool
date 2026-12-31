use crate::unity_bepinex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MONO_BRIDGE_DLL: &[u8] = include_bytes!("../assets/unity/RINIGToolUnityBridge.Mono.dll");
const IL2CPP_BRIDGE_DLL: &[u8] = include_bytes!("../assets/unity/RINIGToolUnityBridge.IL2CPP.dll");
const PLUGIN_FILE_NAME: &str = "RINIGToolUnityBridge.dll";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityLiveField {
    pub id: String,
    pub object_name: String,
    pub class_name: String,
    pub field_name: String,
    pub field_type: String,
    pub category: String,
    pub is_static: bool,
    pub frozen: bool,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UnityTelemetry {
    #[serde(default)]
    pub game_name: String,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub scene_name: String,
    #[serde(default = "default_one_f32")]
    pub time_scale: f32,
    #[serde(default)]
    pub last_ack_seq: u64,
    #[serde(default)]
    pub last_action_msg: String,
    #[serde(default)]
    pub field_count: usize,
    #[serde(default)]
    pub fields: Option<Vec<UnityLiveField>>,
}

fn default_one_f32() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityCommand {
    pub seq: u64,
    pub action: String, // "set_timescale" | "scan_fields" | "refresh_fields" | "set_field" | "freeze_field" | "unfreeze_field"
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_one_f32")]
    pub float_val: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityBridgeStatus {
    pub server_running: bool,
    pub port: u16,
    pub connected: bool,
    pub seconds_since_seen: Option<u64>,
    pub game_name: String,
    pub backend: String,
    pub scene_name: String,
    pub time_scale: f32,
    pub last_action_msg: String,
    pub fields: Vec<UnityLiveField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnityBridgeInstallStatus {
    pub backend: String,
    pub bepinex_installed: bool,
    pub bridge_installed: bool,
    pub plugin_path: String,
}

struct SharedState {
    started: bool,
    port: u16,
    last_seen: Option<Instant>,
    telemetry: UnityTelemetry,
    cached_fields: Vec<UnityLiveField>,
    next_seq: u64,
    commands: VecDeque<UnityCommand>,
}

pub struct UnityBridgeServer {
    state: Arc<Mutex<SharedState>>,
}

impl UnityBridgeServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(SharedState {
                started: false,
                port: 41938,
                last_seen: None,
                telemetry: UnityTelemetry::default(),
                cached_fields: Vec::new(),
                next_seq: 1,
                commands: VecDeque::new(),
            })),
        }
    }

    pub fn ensure_started(&self) -> Result<u16, String> {
        let mut st = self.state.lock().map_err(|_| "Lock error".to_string())?;
        if st.started {
            return Ok(st.port);
        }

        let listener = TcpListener::bind("127.0.0.1:41938")
            .or_else(|_| TcpListener::bind("127.0.0.1:0"))
            .map_err(|e| format!("Gagal membuka server Unity Bridge: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        st.port = port;
        st.started = true;

        let shared = Arc::clone(&self.state);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = handle_client(stream, &shared);
            }
        });

        Ok(port)
    }

    pub fn status(&self) -> UnityBridgeStatus {
        let st = self.state.lock().unwrap();
        let secs = st.last_seen.map(|t| t.elapsed().as_secs());
        let connected = secs.map(|s| s <= 4).unwrap_or(false);
        UnityBridgeStatus {
            server_running: st.started,
            port: st.port,
            connected,
            seconds_since_seen: secs,
            game_name: st.telemetry.game_name.clone(),
            backend: st.telemetry.backend.clone(),
            scene_name: st.telemetry.scene_name.clone(),
            time_scale: st.telemetry.time_scale,
            last_action_msg: st.telemetry.last_action_msg.clone(),
            fields: st.cached_fields.clone(),
        }
    }

    pub fn queue_command(
        &self,
        action: String,
        target_id: Option<String>,
        value: Option<String>,
        query: Option<String>,
        float_val: Option<f32>,
    ) -> Result<u64, String> {
        let _ = self.ensure_started()?;
        let mut st = self.state.lock().map_err(|_| "Lock error".to_string())?;
        let seq = st.next_seq;
        st.next_seq = st.next_seq.saturating_add(1);
        st.commands.push_back(UnityCommand {
            seq,
            action,
            target_id: target_id.unwrap_or_default(),
            value: value.unwrap_or_default(),
            query: query.unwrap_or_default(),
            float_val: float_val.unwrap_or(1.0),
        });
        while st.commands.len() > 64 {
            st.commands.pop_front();
        }
        Ok(seq)
    }
}

fn merge_telemetry(st: &mut SharedState, incoming: UnityTelemetry) {
    let game_changed = !st.telemetry.game_name.is_empty()
        && !incoming.game_name.is_empty()
        && st.telemetry.game_name != incoming.game_name;
    if game_changed {
        st.cached_fields.clear();
    }
    if incoming.last_ack_seq > 0 {
        let ack = incoming.last_ack_seq;
        st.commands.retain(|c| c.seq > ack);
    }
    if let Some(fields) = incoming.fields.clone() {
        st.cached_fields = fields;
    }
    st.telemetry = incoming;
    st.last_seen = Some(Instant::now());
}

fn is_allowed_origin(req_head: &str) -> bool {
    for line in req_head.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("origin") {
                let o = v.trim().to_lowercase();
                if o.is_empty()
                    || o == "null"
                    || o.starts_with("http://127.0.0.1")
                    || o.starts_with("http://localhost")
                {
                    return true;
                }
                return false;
            }
        }
    }
    true
}

fn handle_client(mut stream: TcpStream, shared: &Arc<Mutex<SharedState>>) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_len: usize = 0;

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let hend = pos + 4;
                        header_end = Some(hend);
                        let head_str = String::from_utf8_lossy(&raw[..hend]);
                        for line in head_str.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(hend) = header_end {
                    if raw.len() >= hend + content_len {
                        break;
                    }
                }
                if raw.len() > 2 * 1024 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let hend = match header_end {
        Some(h) => h,
        None => return Ok(()),
    };
    let head = String::from_utf8_lossy(&raw[..hend]).to_string();
    if !is_allowed_origin(&head) {
        let resp = "HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden";
        stream.write_all(resp.as_bytes())?;
        return Ok(());
    }

    let first_line = head.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    let body = if content_len > 0 && raw.len() >= hend + content_len {
        &raw[hend..hend + content_len]
    } else {
        &raw[hend..]
    };

    if method == "POST" && target.starts_with("/unity/telemetry") {
        if let Ok(tel) = serde_json::from_slice::<UnityTelemetry>(body) {
            if let Ok(mut st) = shared.lock() {
                merge_telemetry(&mut st, tel);
            }
        }
        let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
        stream.write_all(resp.as_bytes())?;
        return Ok(());
    }

    if method == "GET" && target.starts_with("/unity/poll") {
        let ack_seq: u64 = target
            .split("ack=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let payload = if let Ok(mut st) = shared.lock() {
            if ack_seq > 0 {
                st.commands.retain(|c| c.seq > ack_seq);
            }
            st.last_seen = Some(Instant::now());
            serde_json::json!({
                "commands": st.commands.iter().cloned().collect::<Vec<_>>()
            })
            .to_string()
        } else {
            "{\"commands\":[]}".to_string()
        };

        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        stream.write_all(resp.as_bytes())?;
        return Ok(());
    }

    let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found";
    stream.write_all(resp.as_bytes())?;
    Ok(())
}

pub fn check_unity_bridge_install(install_dir: &Path) -> Result<UnityBridgeInstallStatus, String> {
    let status = unity_bepinex::inspect_bepinex(install_dir)?;
    let plugin_path = install_dir
        .join("BepInEx")
        .join("plugins")
        .join(PLUGIN_FILE_NAME);
    Ok(UnityBridgeInstallStatus {
        backend: status.backend,
        bepinex_installed: status.bepinex_installed,
        bridge_installed: plugin_path.is_file(),
        plugin_path: plugin_path.to_string_lossy().to_string(),
    })
}

pub fn install_unity_bridge(install_dir: &Path) -> Result<UnityBridgeInstallStatus, String> {
    let status = unity_bepinex::inspect_bepinex(install_dir)?;
    if !status.bepinex_installed {
        return Err(
            "BepInEx belum terpasang di game Unity ini. Klik 'Pasang BepInEx' terlebih dahulu (1 klik) lalu pasang Unity Live Bridge."
                .to_string(),
        );
    }

    let plugins_dir = install_dir.join("BepInEx").join("plugins");
    fs::create_dir_all(&plugins_dir)
        .map_err(|e| format!("Gagal membuat folder BepInEx/plugins: {e}"))?;

    let dll_bytes = if status.backend.eq_ignore_ascii_case("IL2CPP") {
        IL2CPP_BRIDGE_DLL
    } else {
        MONO_BRIDGE_DLL
    };

    let plugin_path = plugins_dir.join(PLUGIN_FILE_NAME);
    fs::write(&plugin_path, dll_bytes)
        .map_err(|e| format!("Gagal memasang RINIGToolUnityBridge.dll: {e}"))?;

    check_unity_bridge_install(install_dir)
}

pub fn uninstall_unity_bridge(install_dir: &Path) -> Result<UnityBridgeInstallStatus, String> {
    let plugin_path = install_dir
        .join("BepInEx")
        .join("plugins")
        .join(PLUGIN_FILE_NAME);
    if plugin_path.is_file() {
        fs::remove_file(&plugin_path)
            .map_err(|e| format!("Gagal menghapus RINIGToolUnityBridge.dll: {e}"))?;
    }
    check_unity_bridge_install(install_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_bridge_telemetry_merge_and_ack_pruning() {
        let mut st = SharedState {
            started: true,
            port: 41938,
            last_seen: None,
            telemetry: UnityTelemetry::default(),
            cached_fields: Vec::new(),
            next_seq: 3,
            commands: VecDeque::from(vec![
                UnityCommand {
                    seq: 1,
                    action: "scan_fields".to_string(),
                    target_id: String::new(),
                    value: String::new(),
                    query: String::new(),
                    float_val: 1.0,
                },
                UnityCommand {
                    seq: 2,
                    action: "set_timescale".to_string(),
                    target_id: String::new(),
                    value: String::new(),
                    query: String::new(),
                    float_val: 2.0,
                },
            ]),
        };

        let f = UnityLiveField {
            id: "I:1:Player.gold".to_string(),
            object_name: "Player".to_string(),
            class_name: "PlayerData".to_string(),
            field_name: "gold".to_string(),
            field_type: "int".to_string(),
            category: "Currency".to_string(),
            is_static: false,
            frozen: false,
            value: "500".to_string(),
        };

        merge_telemetry(
            &mut st,
            UnityTelemetry {
                game_name: "GameA".to_string(),
                backend: "Mono".to_string(),
                scene_name: "Town".to_string(),
                time_scale: 1.0,
                last_ack_seq: 1,
                last_action_msg: "Found 1".to_string(),
                field_count: 1,
                fields: Some(vec![f]),
            },
        );
        assert_eq!(st.commands.len(), 1);
        assert_eq!(st.commands[0].seq, 2);
        assert_eq!(st.cached_fields.len(), 1);

        // Heartbeat without `fields` must preserve cached_fields for same game
        merge_telemetry(
            &mut st,
            UnityTelemetry {
                game_name: "GameA".to_string(),
                backend: "Mono".to_string(),
                scene_name: "Town".to_string(),
                time_scale: 2.0,
                last_ack_seq: 2,
                last_action_msg: "Speed 2x".to_string(),
                field_count: 1,
                fields: None,
            },
        );
        assert_eq!(st.commands.len(), 0);
        assert_eq!(st.cached_fields.len(), 1);

        // Switching to a different Unity game resets cached_fields
        merge_telemetry(
            &mut st,
            UnityTelemetry {
                game_name: "GameB".to_string(),
                backend: "IL2CPP".to_string(),
                scene_name: "Menu".to_string(),
                time_scale: 1.0,
                last_ack_seq: 0,
                last_action_msg: String::new(),
                field_count: 0,
                fields: None,
            },
        );
        assert!(st.cached_fields.is_empty());
    }

    #[test]
    fn unity_bridge_installs_matching_dll_and_uninstalls_cleanly() {
        let dir = std::env::temp_dir().join(format!("rinig_ub_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(dir.join("BepInEx").join("core")).unwrap();
        fs::write(dir.join("GameAssembly.dll"), b"il2cpp").unwrap();

        let st = install_unity_bridge(&dir).unwrap();
        assert_eq!(st.backend, "IL2CPP");
        assert!(st.bridge_installed);
        assert_eq!(fs::read(&st.plugin_path).unwrap(), IL2CPP_BRIDGE_DLL);

        let st2 = uninstall_unity_bridge(&dir).unwrap();
        assert!(!st2.bridge_installed);

        let _ = fs::remove_dir_all(&dir);
    }
}
