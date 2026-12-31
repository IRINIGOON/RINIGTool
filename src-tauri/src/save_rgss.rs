use crate::backup;
use crate::db::{BackupRecord, Database};
use crate::paths::PortablePaths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Ruby Marshal 4.8 Value AST (lossless enough to round-trip RPG Maker XP / VX / VX Ace saves)
#[derive(Debug, Clone)]
pub enum MarshalVal {
    Nil,
    True,
    False,
    Fixnum(i64),
    Float(String),
    Bignum { sign: u8, bytes: Vec<u8> },
    Symbol(String),
    String { bytes: Vec<u8>, ivars: Vec<(String, MarshalVal)> },
    Array(Vec<MarshalVal>),
    Hash { entries: Vec<(MarshalVal, MarshalVal)>, default: Option<Box<MarshalVal>> },
    Object { class_name: String, ivars: Vec<(String, MarshalVal)> },
    Struct { class_name: String, members: Vec<(String, MarshalVal)> },
    UserDefined { class_name: String, data: Vec<u8>, ivars: Vec<(String, MarshalVal)> },
    UserMarshal { class_name: String, data: Box<MarshalVal> },
    Regexp { pattern: Vec<u8>, flags: u8, ivars: Vec<(String, MarshalVal)> },
    ClassRef(String),
    ModuleRef(String),
    ObjectLink(usize),
}

struct MarshalReader<'a> {
    data: &'a [u8],
    pos: usize,
    symbols: Vec<String>,
    objects: Vec<MarshalVal>,
}

impl<'a> MarshalReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            symbols: Vec::new(),
            objects: Vec::new(),
        }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        if self.pos >= self.data.len() {
            return Err("EOF tak terduga saat membaca Ruby Marshal".to_string());
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, String> {
        if self.pos + n > self.data.len() {
            return Err(format!(
                "EOF tak terduga: butuh {n} byte di offset {}",
                self.pos
            ));
        }
        let out = self.data[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(out)
    }

    fn read_fixnum(&mut self) -> Result<i64, String> {
        let c = self.read_u8()? as i8;
        if c == 0 {
            return Ok(0);
        }
        if c > 0 {
            if c >= 5 {
                return Ok((c as i64) - 5);
            }
            let len = c as usize;
            let mut val: i64 = 0;
            for i in 0..len {
                let b = self.read_u8()? as i64;
                val |= b << (8 * i);
            }
            Ok(val)
        } else {
            if c <= -5 {
                return Ok((c as i64) + 5);
            }
            let len = (-c) as usize;
            let mut val: i64 = -1;
            for i in 0..len {
                let b = self.read_u8()? as i64;
                val &= !(0xFF << (8 * i));
                val |= b << (8 * i);
            }
            Ok(val)
        }
    }

    fn read_symbol(&mut self) -> Result<String, String> {
        let tag = self.read_u8()?;
        match tag {
            b':' => self.read_symbol_body(),
            b';' => {
                let idx = self.read_fixnum()? as usize;
                self.symbols
                    .get(idx)
                    .cloned()
                    .ok_or_else(|| format!("Symbol link index tidak valid: {idx}"))
            }
            other => Err(format!("Diharapkan symbol (':'/';'), dapat 0x{other:02X}")),
        }
    }

    fn read_symbol_body(&mut self) -> Result<String, String> {
        let len = self.read_fixnum()? as usize;
        let bytes = self.read_bytes(len)?;
        let s = String::from_utf8_lossy(&bytes).to_string();
        self.symbols.push(s.clone());
        Ok(s)
    }

    fn read_ivars(&mut self) -> Result<Vec<(String, MarshalVal)>, String> {
        let count = self.read_fixnum()? as usize;
        let mut ivars = Vec::with_capacity(count.min(1024));
        for _ in 0..count {
            let k = self.read_symbol()?;
            let v = self.read_value()?;
            ivars.push((k, v));
        }
        Ok(ivars)
    }

    fn register_obj_placeholder(&mut self) -> usize {
        let idx = self.objects.len();
        self.objects.push(MarshalVal::Nil);
        idx
    }

    fn read_stream(&mut self) -> Result<MarshalVal, String> {
        let major = self.read_u8()?;
        let minor = self.read_u8()?;
        if major != 4 || minor != 8 {
            return Err(format!(
                "Versi Ruby Marshal tidak didukung: {major}.{minor} (harus 4.8)"
            ));
        }
        self.symbols.clear();
        self.objects.clear();
        self.read_value()
    }

    fn read_value(&mut self) -> Result<MarshalVal, String> {
        let tag = self.read_u8()?;
        match tag {
            b'0' => Ok(MarshalVal::Nil),
            b'T' => Ok(MarshalVal::True),
            b'F' => Ok(MarshalVal::False),
            b'i' => Ok(MarshalVal::Fixnum(self.read_fixnum()?)),
            b':' => Ok(MarshalVal::Symbol(self.read_symbol_body()?)),
            b';' => {
                let idx = self.read_fixnum()? as usize;
                let sym = self
                    .symbols
                    .get(idx)
                    .cloned()
                    .ok_or_else(|| format!("Symbol link index tidak valid: {idx}"))?;
                Ok(MarshalVal::Symbol(sym))
            }
            b'@' => {
                let idx = self.read_fixnum()? as usize;
                Ok(MarshalVal::ObjectLink(idx))
            }
            b'f' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let bytes = self.read_bytes(len)?;
                let val = MarshalVal::Float(String::from_utf8_lossy(&bytes).to_string());
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'l' => {
                let idx = self.register_obj_placeholder();
                let sign = self.read_u8()?;
                let short_len = self.read_fixnum()? as usize;
                let bytes = self.read_bytes(short_len * 2)?;
                let val = MarshalVal::Bignum { sign, bytes };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'"' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let bytes = self.read_bytes(len)?;
                let val = MarshalVal::String {
                    bytes,
                    ivars: Vec::new(),
                };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'I' => {
                let inner = self.read_value()?;
                let ivars = self.read_ivars()?;
                match inner {
                    MarshalVal::String { bytes, .. } => Ok(MarshalVal::String { bytes, ivars }),
                    MarshalVal::Regexp { pattern, flags, .. } => {
                        Ok(MarshalVal::Regexp { pattern, flags, ivars })
                    }
                    MarshalVal::UserDefined {
                        class_name, data, ..
                    } => Ok(MarshalVal::UserDefined {
                        class_name,
                        data,
                        ivars,
                    }),
                    other => Ok(other),
                }
            }
            b'[' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let mut arr = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    arr.push(self.read_value()?);
                }
                let val = MarshalVal::Array(arr);
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'{' | b'}' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let mut entries = Vec::with_capacity(len.min(4096));
                for _ in 0..len {
                    let k = self.read_value()?;
                    let v = self.read_value()?;
                    entries.push((k, v));
                }
                let default = if tag == b'}' {
                    Some(Box::new(self.read_value()?))
                } else {
                    None
                };
                let val = MarshalVal::Hash { entries, default };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'o' => {
                let idx = self.register_obj_placeholder();
                let class_name = self.read_symbol()?;
                let ivars = self.read_ivars()?;
                let val = MarshalVal::Object { class_name, ivars };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'S' => {
                let idx = self.register_obj_placeholder();
                let class_name = self.read_symbol()?;
                let members = self.read_ivars()?;
                let val = MarshalVal::Struct {
                    class_name,
                    members,
                };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'u' => {
                let idx = self.register_obj_placeholder();
                let class_name = self.read_symbol()?;
                let len = self.read_fixnum()? as usize;
                let data = self.read_bytes(len)?;
                let val = MarshalVal::UserDefined {
                    class_name,
                    data,
                    ivars: Vec::new(),
                };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'U' => {
                let idx = self.register_obj_placeholder();
                let class_name = self.read_symbol()?;
                let data = Box::new(self.read_value()?);
                let val = MarshalVal::UserMarshal { class_name, data };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'/' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let pattern = self.read_bytes(len)?;
                let flags = self.read_u8()?;
                let val = MarshalVal::Regexp {
                    pattern,
                    flags,
                    ivars: Vec::new(),
                };
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'c' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let bytes = self.read_bytes(len)?;
                let val = MarshalVal::ClassRef(String::from_utf8_lossy(&bytes).to_string());
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'm' => {
                let idx = self.register_obj_placeholder();
                let len = self.read_fixnum()? as usize;
                let bytes = self.read_bytes(len)?;
                let val = MarshalVal::ModuleRef(String::from_utf8_lossy(&bytes).to_string());
                self.objects[idx] = val.clone();
                Ok(val)
            }
            b'e' => {
                // Extended object: module symbol + inner value
                let _mod_sym = self.read_symbol()?;
                self.read_value()
            }
            other => Err(format!(
                "Tag Ruby Marshal tidak dikenali: 0x{other:02X} ('{}') di offset {}",
                other as char,
                self.pos - 1
            )),
        }
    }
}

struct MarshalWriter {
    out: Vec<u8>,
    symbols: HashMap<String, usize>,
}

impl MarshalWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            symbols: HashMap::new(),
        }
    }

    fn write_stream(&mut self, val: &MarshalVal) {
        self.symbols.clear();
        self.out.push(4);
        self.out.push(8);
        self.write_value(val);
    }

    fn write_fixnum(&mut self, v: i64) {
        if v == 0 {
            self.out.push(0);
        } else if (1..=122).contains(&v) {
            self.out.push((v + 5) as u8);
        } else if (-123..=-1).contains(&v) {
            self.out.push(((v - 5) as i8) as u8);
        } else if v > 0 {
            let mut bytes = Vec::new();
            let mut x = v;
            while x > 0 {
                bytes.push((x & 0xFF) as u8);
                x >>= 8;
            }
            self.out.push(bytes.len() as u8);
            self.out.extend_from_slice(&bytes);
        } else {
            let mut bytes = Vec::new();
            let mut x = v;
            loop {
                bytes.push((x & 0xFF) as u8);
                x >>= 8;
                if x == -1 {
                    break;
                }
            }
            self.out.push((-(bytes.len() as i8)) as u8);
            self.out.extend_from_slice(&bytes);
        }
    }

    fn write_symbol(&mut self, sym: &str) {
        if let Some(&idx) = self.symbols.get(sym) {
            self.out.push(b';');
            self.write_fixnum(idx as i64);
        } else {
            let idx = self.symbols.len();
            self.symbols.insert(sym.to_string(), idx);
            self.out.push(b':');
            self.write_fixnum(sym.len() as i64);
            self.out.extend_from_slice(sym.as_bytes());
        }
    }

    fn write_ivars(&mut self, ivars: &[(String, MarshalVal)]) {
        self.write_fixnum(ivars.len() as i64);
        for (k, v) in ivars {
            self.write_symbol(k);
            self.write_value(v);
        }
    }

    fn write_value(&mut self, val: &MarshalVal) {
        match val {
            MarshalVal::Nil => self.out.push(b'0'),
            MarshalVal::True => self.out.push(b'T'),
            MarshalVal::False => self.out.push(b'F'),
            MarshalVal::Fixnum(n) => {
                self.out.push(b'i');
                self.write_fixnum(*n);
            }
            MarshalVal::Symbol(s) => self.write_symbol(s),
            MarshalVal::ObjectLink(idx) => {
                self.out.push(b'@');
                self.write_fixnum(*idx as i64);
            }
            MarshalVal::Float(s) => {
                self.out.push(b'f');
                self.write_fixnum(s.len() as i64);
                self.out.extend_from_slice(s.as_bytes());
            }
            MarshalVal::Bignum { sign, bytes } => {
                self.out.push(b'l');
                self.out.push(*sign);
                self.write_fixnum((bytes.len() / 2) as i64);
                self.out.extend_from_slice(bytes);
            }
            MarshalVal::String { bytes, ivars } => {
                if !ivars.is_empty() {
                    self.out.push(b'I');
                }
                self.out.push(b'"');
                self.write_fixnum(bytes.len() as i64);
                self.out.extend_from_slice(bytes);
                if !ivars.is_empty() {
                    self.write_ivars(ivars);
                }
            }
            MarshalVal::Array(arr) => {
                self.out.push(b'[');
                self.write_fixnum(arr.len() as i64);
                for item in arr {
                    self.write_value(item);
                }
            }
            MarshalVal::Hash { entries, default } => {
                self.out.push(if default.is_some() { b'}' } else { b'{' });
                self.write_fixnum(entries.len() as i64);
                for (k, v) in entries {
                    self.write_value(k);
                    self.write_value(v);
                }
                if let Some(d) = default {
                    self.write_value(d);
                }
            }
            MarshalVal::Object { class_name, ivars } => {
                self.out.push(b'o');
                self.write_symbol(class_name);
                self.write_ivars(ivars);
            }
            MarshalVal::Struct {
                class_name,
                members,
            } => {
                self.out.push(b'S');
                self.write_symbol(class_name);
                self.write_ivars(members);
            }
            MarshalVal::UserDefined {
                class_name,
                data,
                ivars,
            } => {
                if !ivars.is_empty() {
                    self.out.push(b'I');
                }
                self.out.push(b'u');
                self.write_symbol(class_name);
                self.write_fixnum(data.len() as i64);
                self.out.extend_from_slice(data);
                if !ivars.is_empty() {
                    self.write_ivars(ivars);
                }
            }
            MarshalVal::UserMarshal { class_name, data } => {
                self.out.push(b'U');
                self.write_symbol(class_name);
                self.write_value(data);
            }
            MarshalVal::Regexp {
                pattern,
                flags,
                ivars,
            } => {
                if !ivars.is_empty() {
                    self.out.push(b'I');
                }
                self.out.push(b'/');
                self.write_fixnum(pattern.len() as i64);
                self.out.extend_from_slice(pattern);
                self.out.push(*flags);
                if !ivars.is_empty() {
                    self.write_ivars(ivars);
                }
            }
            MarshalVal::ClassRef(s) => {
                self.out.push(b'c');
                self.write_fixnum(s.len() as i64);
                self.out.extend_from_slice(s.as_bytes());
            }
            MarshalVal::ModuleRef(s) => {
                self.out.push(b'm');
                self.write_fixnum(s.len() as i64);
                self.out.extend_from_slice(s.as_bytes());
            }
        }
    }
}

// ============================================================================
// High-Level RPG Maker XP / VX / VX Ace Save View & Patcher
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssActorView {
    pub id: i64,
    pub name: String,
    pub level: i64,
    pub hp: i64,
    pub mp: i64,
    pub exp: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssSwitchView {
    pub id: usize,
    pub value: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssVariableView {
    pub id: usize,
    pub value: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssSaveView {
    pub path: String,
    pub variant: String, // "RGSS3 (.rvdata2)" | "RGSS1/2 (.rxdata/.rvdata)"
    pub stream_count: usize,
    pub gold: i64,
    pub steps: i64,
    pub actors: Vec<RgssActorView>,
    pub switches: Vec<RgssSwitchView>,
    pub variables: Vec<RgssVariableView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssActorPatch {
    pub id: i64,
    pub level: Option<i64>,
    pub hp: Option<i64>,
    pub mp: Option<i64>,
    pub exp: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgssSavePatch {
    pub gold: Option<i64>,
    pub steps: Option<i64>,
    pub actors: Vec<RgssActorPatch>,
    pub switches: Vec<RgssSwitchView>,
    pub variables: Vec<RgssVariableView>,
}

fn parse_all_streams(raw: &[u8]) -> Result<Vec<MarshalVal>, String> {
    let mut reader = MarshalReader::new(raw);
    let mut streams = Vec::new();
    while reader.pos + 2 <= raw.len() {
        let val = reader.read_stream()?;
        streams.push(val);
    }
    if streams.is_empty() {
        return Err("File tidak berisi stream Ruby Marshal 4.8 yang valid.".to_string());
    }
    Ok(streams)
}

pub fn load_rgss_save(path: &Path) -> Result<RgssSaveView, String> {
    let raw = fs::read(path).map_err(|e| format!("Gagal membaca file RGSS: {e}"))?;
    let streams = parse_all_streams(&raw)?;

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();
    let variant = if ext == "rvdata2" {
        "RPG Maker VX Ace (RGSS3 .rvdata2)".to_string()
    } else if ext == "rvdata" {
        "RPG Maker VX (RGSS2 .rvdata)".to_string()
    } else {
        "RPG Maker XP (RGSS1 .rxdata)".to_string()
    };

    let mut gold = 0i64;
    let mut steps = 0i64;
    let mut actors = Vec::new();
    let mut switches = Vec::new();
    let mut variables = Vec::new();

    for stream in &streams {
        extract_rgss_objects(stream, &mut gold, &mut steps, &mut actors, &mut switches, &mut variables);
    }

    Ok(RgssSaveView {
        path: path.to_string_lossy().to_string(),
        variant,
        stream_count: streams.len(),
        gold,
        steps,
        actors,
        switches,
        variables,
    })
}

pub fn apply_rgss_patch(
    paths: &PortablePaths,
    db: &Database,
    save_path: &Path,
    game_id: Option<String>,
    patch: &RgssSavePatch,
) -> Result<BackupRecord, String> {
    let raw = fs::read(save_path).map_err(|e| format!("Gagal membaca file RGSS: {e}"))?;
    let mut streams = parse_all_streams(&raw)?;

    for stream in &mut streams {
        patch_rgss_objects(stream, patch);
    }

    let mut writer = MarshalWriter::new();
    for s in &streams {
        writer.write_stream(s);
    }

    // Sanity round-trip check before touching the user's save file!
    parse_all_streams(&writer.out)
        .map_err(|e| format!("Verifikasi re-encode Ruby Marshal gagal (save asli aman): {e}"))?;

    let backup_rec = backup::create_backup(
        paths,
        db,
        save_path,
        game_id,
        "Auto-backup sebelum edit RGSS Save",
        "auto",
    )?;

    fs::write(save_path, &writer.out)
        .map_err(|e| format!("Gagal menulis file save RGSS: {e}"))?;

    Ok(backup_rec)
}

fn find_ivar<'a>(ivars: &'a [(String, MarshalVal)], name: &str) -> Option<&'a MarshalVal> {
    ivars.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn find_ivar_mut<'a>(
    ivars: &'a mut [(String, MarshalVal)],
    name: &str,
) -> Option<&'a mut MarshalVal> {
    ivars.iter_mut().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn as_i64(v: &MarshalVal) -> Option<i64> {
    match v {
        MarshalVal::Fixnum(n) => Some(*n),
        _ => None,
    }
}

fn as_string(v: &MarshalVal) -> Option<String> {
    match v {
        MarshalVal::String { bytes, .. } => Some(String::from_utf8_lossy(bytes).to_string()),
        _ => None,
    }
}

fn extract_rgss_objects(
    val: &MarshalVal,
    gold: &mut i64,
    steps: &mut i64,
    actors: &mut Vec<RgssActorView>,
    switches: &mut Vec<RgssSwitchView>,
    variables: &mut Vec<RgssVariableView>,
) {
    match val {
        MarshalVal::Hash { entries, .. } => {
            for (_, v) in entries {
                extract_rgss_objects(v, gold, steps, actors, switches, variables);
            }
        }
        MarshalVal::Object { class_name, ivars } => match class_name.as_str() {
            "Game_Party" => {
                if let Some(g) = find_ivar(ivars, "@gold").and_then(as_i64) {
                    *gold = g;
                }
                if let Some(s) = find_ivar(ivars, "@steps").and_then(as_i64) {
                    *steps = s;
                }
            }
            "Game_Actors" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar(ivars, "@data") {
                    for item in arr {
                        if let MarshalVal::Object {
                            class_name: cn,
                            ivars: a_ivars,
                        } = item
                        {
                            if cn == "Game_Actor" {
                                let id = find_ivar(a_ivars, "@actor_id")
                                    .and_then(as_i64)
                                    .unwrap_or(0);
                                let name = find_ivar(a_ivars, "@name")
                                    .and_then(as_string)
                                    .unwrap_or_else(|| format!("Actor #{id}"));
                                let level = find_ivar(a_ivars, "@level")
                                    .and_then(as_i64)
                                    .unwrap_or(1);
                                let hp = find_ivar(a_ivars, "@hp").and_then(as_i64).unwrap_or(0);
                                let mp = find_ivar(a_ivars, "@mp")
                                    .or_else(|| find_ivar(a_ivars, "@sp"))
                                    .and_then(as_i64)
                                    .unwrap_or(0);
                                let exp = find_ivar(a_ivars, "@exp")
                                    .and_then(as_i64)
                                    .unwrap_or(0);
                                actors.push(RgssActorView {
                                    id,
                                    name,
                                    level,
                                    hp,
                                    mp,
                                    exp,
                                });
                            }
                        }
                    }
                }
            }
            "Game_Switches" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar(ivars, "@data") {
                    for (idx, item) in arr.iter().enumerate() {
                        if idx == 0 {
                            continue;
                        }
                        let b = matches!(item, MarshalVal::True);
                        if b || idx <= 60 {
                            switches.push(RgssSwitchView { id: idx, value: b });
                        }
                    }
                }
            }
            "Game_Variables" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar(ivars, "@data") {
                    for (idx, item) in arr.iter().enumerate() {
                        if idx == 0 {
                            continue;
                        }
                        if let MarshalVal::Fixnum(n) = item {
                            if *n != 0 || idx <= 60 {
                                variables.push(RgssVariableView { id: idx, value: *n });
                            }
                        } else if idx <= 60 {
                            variables.push(RgssVariableView { id: idx, value: 0 });
                        }
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn patch_rgss_objects(val: &mut MarshalVal, patch: &RgssSavePatch) {
    match val {
        MarshalVal::Hash { entries, .. } => {
            for (_, v) in entries {
                patch_rgss_objects(v, patch);
            }
        }
        MarshalVal::Object { class_name, ivars } => match class_name.as_str() {
            "Game_Party" => {
                if let Some(g) = patch.gold {
                    if let Some(v) = find_ivar_mut(ivars, "@gold") {
                        *v = MarshalVal::Fixnum(g);
                    }
                }
                if let Some(s) = patch.steps {
                    if let Some(v) = find_ivar_mut(ivars, "@steps") {
                        *v = MarshalVal::Fixnum(s);
                    }
                }
            }
            "Game_Actors" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar_mut(ivars, "@data") {
                    for item in arr.iter_mut() {
                        if let MarshalVal::Object {
                            class_name: cn,
                            ivars: a_ivars,
                        } = item
                        {
                            if cn == "Game_Actor" {
                                let id = find_ivar(a_ivars, "@actor_id")
                                    .and_then(as_i64)
                                    .unwrap_or(-1);
                                if let Some(ap) = patch.actors.iter().find(|a| a.id == id) {
                                    if let Some(lv) = ap.level {
                                        if let Some(v) = find_ivar_mut(a_ivars, "@level") {
                                            *v = MarshalVal::Fixnum(lv);
                                        }
                                    }
                                    if let Some(hp) = ap.hp {
                                        if let Some(v) = find_ivar_mut(a_ivars, "@hp") {
                                            *v = MarshalVal::Fixnum(hp);
                                        }
                                    }
                                    if let Some(mp) = ap.mp {
                                        if let Some(v) = find_ivar_mut(a_ivars, "@mp") {
                                            *v = MarshalVal::Fixnum(mp);
                                        } else if let Some(v) = find_ivar_mut(a_ivars, "@sp") {
                                            *v = MarshalVal::Fixnum(mp);
                                        }
                                    }
                                    if let Some(exp) = ap.exp {
                                        if let Some(v) = find_ivar_mut(a_ivars, "@exp") {
                                            *v = MarshalVal::Fixnum(exp);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "Game_Switches" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar_mut(ivars, "@data") {
                    for sp in &patch.switches {
                        while arr.len() <= sp.id {
                            arr.push(MarshalVal::Nil);
                        }
                        arr[sp.id] = if sp.value {
                            MarshalVal::True
                        } else {
                            MarshalVal::False
                        };
                    }
                }
            }
            "Game_Variables" => {
                if let Some(MarshalVal::Array(arr)) = find_ivar_mut(ivars, "@data") {
                    for vp in &patch.variables {
                        while arr.len() <= vp.id {
                            arr.push(MarshalVal::Fixnum(0));
                        }
                        arr[vp.id] = MarshalVal::Fixnum(vp.value);
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marshal_roundtrip_and_patch_vx_ace() {
        let root = MarshalVal::Hash {
            entries: vec![
                (
                    MarshalVal::Symbol("party".to_string()),
                    MarshalVal::Object {
                        class_name: "Game_Party".to_string(),
                        ivars: vec![
                            ("@gold".to_string(), MarshalVal::Fixnum(500)),
                            ("@steps".to_string(), MarshalVal::Fixnum(42)),
                        ],
                    },
                ),
                (
                    MarshalVal::Symbol("actors".to_string()),
                    MarshalVal::Object {
                        class_name: "Game_Actors".to_string(),
                        ivars: vec![(
                            "@data".to_string(),
                            MarshalVal::Array(vec![
                                MarshalVal::Nil,
                                MarshalVal::Object {
                                    class_name: "Game_Actor".to_string(),
                                    ivars: vec![
                                        ("@actor_id".to_string(), MarshalVal::Fixnum(1)),
                                        (
                                            "@name".to_string(),
                                            MarshalVal::String {
                                                bytes: b"Ralph".to_vec(),
                                                ivars: vec![],
                                            },
                                        ),
                                        ("@level".to_string(), MarshalVal::Fixnum(5)),
                                        ("@hp".to_string(), MarshalVal::Fixnum(250)),
                                        ("@mp".to_string(), MarshalVal::Fixnum(80)),
                                    ],
                                },
                            ]),
                        )],
                    },
                ),
            ],
            default: None,
        };

        let mut writer = MarshalWriter::new();
        writer.write_stream(&root);

        let mut parsed = parse_all_streams(&writer.out).expect("parse ok");
        assert_eq!(parsed.len(), 1);

        let patch = RgssSavePatch {
            gold: Some(999999),
            steps: None,
            actors: vec![RgssActorPatch {
                id: 1,
                level: Some(99),
                hp: Some(9999),
                mp: Some(999),
                exp: None,
            }],
            switches: vec![],
            variables: vec![],
        };
        patch_rgss_objects(&mut parsed[0], &patch);

        let mut writer2 = MarshalWriter::new();
        writer2.write_stream(&parsed[0]);
        let reparsed = parse_all_streams(&writer2.out).expect("reparse ok");

        let mut g = 0;
        let mut s = 0;
        let mut acts = vec![];
        let mut sw = vec![];
        let mut vr = vec![];
        extract_rgss_objects(&reparsed[0], &mut g, &mut s, &mut acts, &mut sw, &mut vr);
        assert_eq!(g, 999999);
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].level, 99);
        assert_eq!(acts[0].hp, 9999);
    }
}
