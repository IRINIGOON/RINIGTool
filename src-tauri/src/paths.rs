use std::fs;
use std::path::PathBuf;

/// Resolves the 100% portable data directory for RINIGTool.
/// - In dev (`target/debug/...`), resolves to `<repo_root>/data`.
/// - In portable release builds, resolves to `<exe_dir>/data`.
/// Never writes to global user directories or `AppData`.
#[derive(Debug, Clone)]
pub struct PortablePaths {
    pub root_data: PathBuf,
    pub db_file: PathBuf,
    pub backups_dir: PathBuf,
    pub cheat_tables_dir: PathBuf,
}

impl PortablePaths {
    pub fn init() -> Result<Self, String> {
        let base_dir = Self::detect_base_dir()?;
        let root_data = base_dir.join("data");
        let backups_dir = root_data.join("backups");
        let cheat_tables_dir = root_data.join("cheat_tables");
        let db_file = root_data.join("rinigtool.db");

        fs::create_dir_all(&root_data)
            .map_err(|e| format!("Gagal membuat folder data portable: {e}"))?;
        fs::create_dir_all(&backups_dir)
            .map_err(|e| format!("Gagal membuat folder backups: {e}"))?;
        fs::create_dir_all(&cheat_tables_dir)
            .map_err(|e| format!("Gagal membuat folder cheat_tables: {e}"))?;

        Ok(Self {
            root_data,
            db_file,
            backups_dir,
            cheat_tables_dir,
        })
    }

    fn detect_base_dir() -> Result<PathBuf, String> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                // Detect cargo dev layout: <root>/src-tauri/target/{debug,release}/rinigtool.exe
                let is_cargo_target = exe_dir
                    .ancestors()
                    .nth(2)
                    .and_then(|p| p.file_name())
                    .map(|n| n == "src-tauri")
                    .unwrap_or(false);

                if is_cargo_target {
                    if let Some(repo_root) = exe_dir.ancestors().nth(3) {
                        return Ok(repo_root.to_path_buf());
                    }
                }
                return Ok(exe_dir.to_path_buf());
            }
        }
        std::env::current_dir().map_err(|e| format!("Gagal membaca direktori kerja: {e}"))
    }
}
