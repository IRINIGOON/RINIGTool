use crate::db::{BackupRecord, Database};
use crate::paths::PortablePaths;
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use uuid::Uuid;

pub fn create_backup(
    paths: &PortablePaths,
    db: &Database,
    original_path: &Path,
    game_id: Option<String>,
    label: &str,
    kind: &str,
) -> Result<BackupRecord, String> {
    if !original_path.exists() || !original_path.is_file() {
        return Err(format!(
            "File save tidak ditemukan untuk dibackup: {}",
            original_path.display()
        ));
    }

    let bytes = fs::read(original_path)
        .map_err(|e| format!("Gagal membaca file save untuk backup: {e}"))?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = format!("{:x}", hasher.finalize());

    let id = Uuid::new_v4().to_string();
    let timestamp = Utc::now().format("%Y%m%d_%H%M%S").to_string();
    let orig_name = original_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "save.dat".to_string());

    let sub_folder = game_id.clone().unwrap_or_else(|| "standalone".to_string());
    let dest_dir = paths.backups_dir.join(sub_folder);
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Gagal membuat folder backup: {e}"))?;

    let backup_file_name = format!("{}_{}_{}", timestamp, &id[..8], orig_name);
    let backup_path = dest_dir.join(backup_file_name);

    fs::write(&backup_path, &bytes)
        .map_err(|e| format!("Gagal menulis file backup: {e}"))?;

    let record = BackupRecord {
        id,
        game_id,
        original_path: original_path.to_string_lossy().to_string(),
        backup_path: backup_path.to_string_lossy().to_string(),
        label: if label.trim().is_empty() {
            format!("Backup {}", orig_name)
        } else {
            label.trim().to_string()
        },
        kind: kind.to_string(),
        size_bytes: bytes.len() as i64,
        sha256,
        created_at: Utc::now().to_rfc3339(),
    };

    db.insert_backup(&record)?;
    Ok(record)
}

pub fn restore_backup(
    paths: &PortablePaths,
    db: &Database,
    backup_id: &str,
) -> Result<BackupRecord, String> {
    let record = db
        .get_backup(backup_id)?
        .ok_or_else(|| format!("Backup ID tidak ditemukan: {backup_id}"))?;

    let backup_path = Path::new(&record.backup_path);
    let original_path = Path::new(&record.original_path);

    if !backup_path.exists() {
        return Err(format!(
            "File backup fisik sudah tidak ada: {}",
            backup_path.display()
        ));
    }

    // Safety net: create a quick pre-restore backup of current file if it exists
    if original_path.exists() {
        let _ = create_backup(
            paths,
            db,
            original_path,
            record.game_id.clone(),
            "Auto-backup sebelum Restore",
            "auto",
        );
    }

    if let Some(parent) = original_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    fs::copy(backup_path, original_path)
        .map_err(|e| format!("Gagal merestore file backup: {e}"))?;

    Ok(record)
}
