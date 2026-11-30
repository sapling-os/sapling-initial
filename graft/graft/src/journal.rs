use crate::db::*;
use crate::install::sync_dir;
use std::fs::File;
use std::io::Write;
use std::path::Path;

pub struct Journal {
    file: File,
}

impl Journal {
    pub fn create(txn_dir: &Path, pkg: &str) -> Result<Self, String> {
        let path = txn_dir.join("journal");
        let mut file = File::create(&path).map_err(|e| {
            format!(
                "Couldn't create transaction journal '{}': {}",
                path.display(),
                e
            )
        })?;

        file.write_all(format!("pkg={}\n", escape_str(pkg)).as_bytes())
            .map_err(|e| format!("Couldn't write transaction journal: {}", e))?;

        file.sync_all()
            .map_err(|e| format!("Couldn't sync transaction journal: {}", e))?;

        sync_dir(txn_dir).map_err(|e| {
            format!(
                "Couldn't sync transaction directory '{}': {}",
                txn_dir.display(),
                e
            )
        })?;

        Ok(Self { file })
    }

    pub fn record(
        &mut self,
        kind: FileKind,
        backup: Option<&Path>,
        relative: &Path,
    ) -> Result<(), String> {
        let kind_char = match kind {
            FileKind::Regular => 'F',
            FileKind::Directory => 'D',
            FileKind::Symlink => 'L',
        };

        let backup_name = backup
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "-".to_string());

        let line = format!(
            "{}\t{}\t{}\n",
            kind_char,
            backup_name,
            escape_str(&relative.to_string_lossy())
        );

        self.file
            .write_all(line.as_bytes())
            .map_err(|e| format!("Couldn't write transaction journal: {}", e))?;

        self.file
            .sync_all()
            .map_err(|e| format!("Couldn't sync transaction journal: {}", e))
    }
}
