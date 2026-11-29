use std::fs;
use std::path::Path;
use std::io;

use crate::db::*;
use crate::ui;
use crate::install::{sync_dir, rollback, FileAction};

pub fn recover_interrupted_installs(db: &Database) -> Result<(), String> {
    let tmp_dir = db.tmp_dir();

    if !tmp_dir.is_dir() {
        return Ok(());
    }

    let mut recovered = 0usize;

    for entry in fs::read_dir(tmp_dir)
        .map_err(|e| format!("Couldn't scan '{}': {}", tmp_dir.display(), e))?
    {
        let entry = entry.map_err(|e| {
            format!("Couldn't scan '{}': {}", tmp_dir.display(), e)
        })?;

        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if name.starts_with(".install-txn-") {
            recover_transaction(db, &path)?;
            recovered += 1;
        } else if name.starts_with(".stage-") {
            fs::remove_dir_all(&path).map_err(|e| {
                format!("Couldn't remove stale stage '{}': {}", path.display(), e)
            })?;
        } else if name.starts_with(".backup-") {
            recover_legacy_backup(db, &path, &name)?;
        }
    }

    if recovered > 0 {
        ui::step(format!("Recovered {} interrupted install(s)", recovered));
    }

    Ok(())
}

fn recover_transaction(db: &Database, txn_dir: &Path) -> Result<(), String> {
    let journal_path = txn_dir.join("journal");

    let text = match fs::read_to_string(&journal_path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound && transaction_is_empty(txn_dir) => {
            fs::remove_dir_all(txn_dir).map_err(|e| {
                format!(
                    "Couldn't remove empty transaction '{}': {}",
                    txn_dir.display(),
                    e
                )
            })?;
            return Ok(());
        }
        Err(e) => {
            return Err(format!(
                "Interrupted install at '{}' has no readable journal: {}",
                txn_dir.display(),
                e
            ));
        }
    };

    let mut lines = text.lines();
    let header = lines.next().unwrap_or("");

    let pkg = header
        .strip_prefix("pkg=")
        .map(unescape_str)
        .filter(|pkg| !pkg.is_empty())
        .ok_or_else(|| {
            format!(
                "Corrupt journal '{}': missing package header",
                journal_path.display()
            )
        })?;

    let mut actions = Vec::new();

    for (idx, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }

        let line_num = idx + 2;
        let mut parts = line.splitn(3, '\t');

        let kind_str = parts.next().ok_or_else(|| {
            format!(
                "Corrupt journal '{}' line {}: missing kind",
                journal_path.display(),
                line_num
            )
        })?;
        let backup_str = parts.next().ok_or_else(|| {
            format!(
                "Corrupt journal '{}' line {}: missing backup",
                journal_path.display(),
                line_num
            )
        })?;
        let path_str = parts.next().ok_or_else(|| {
            format!(
                "Corrupt journal '{}' line {}: missing path",
                journal_path.display(),
                line_num
            )
        })?;

        let kind = match kind_str {
            "F" => FileKind::Regular,
            "D" => FileKind::Directory,
            "L" => FileKind::Symlink,
            other => {
                return Err(format!(
                    "Corrupt journal '{}' line {}: unknown kind '{}'",
                    journal_path.display(),
                    line_num,
                    other
                ));
            }
        };

        let backup = if backup_str == "-" {
            None
        } else {
            Some(txn_dir.join(backup_str))
        };

        actions.push(FileAction {
            target: db.root_path().join(unescape_str(path_str)),
            backup,
            installed_kind: kind,
        });
    }

    let marker = txn_dir.join("commit-started");
    let stage = txn_dir.join("db-stage");
    let db_backup = txn_dir.join("db-backup");
    let final_dir = db.installed_dir().join(&pkg);

    let committed = marker.exists() && !stage.exists() && final_dir.exists();

    if committed {
        if db_backup.exists() {
            fs::remove_dir_all(&db_backup).map_err(|e| {
                format!(
                    "Couldn't remove database backup '{}': {}",
                    db_backup.display(),
                    e
                )
            })?;
        }

        fs::remove_dir_all(txn_dir).map_err(|e| {
            format!(
                "Couldn't remove transaction '{}': {}",
                txn_dir.display(),
                e
            )
        })?;

        return Ok(());
    }

    let _ = fs::remove_file(&marker);
    let _ = sync_dir(txn_dir);

    let actions: Vec<FileAction> = actions
        .into_iter()
        .filter(|action| match &action.backup {
            Some(backup) => fs::symlink_metadata(backup).is_ok(),
            None => true,
        })
        .collect();

    let rollback_errors = rollback(&actions);

    if !rollback_errors.is_empty() {
        return Err(format!(
            "Couldn't roll back interrupted install of '{}' in '{}': {}",
            pkg,
            txn_dir.display(),
            rollback_errors.join("; ")
        ));
    }

    if db_backup.exists() {
        if final_dir.exists() {
            fs::remove_dir_all(&final_dir).map_err(|e| {
                format!(
                    "Couldn't remove partial database entry '{}': {}",
                    final_dir.display(),
                    e
                )
            })?;
        }

        fs::rename(&db_backup, &final_dir).map_err(|e| {
            format!(
                "Couldn't restore database backup '{}' to '{}': {}",
                db_backup.display(),
                final_dir.display(),
                e
            )
        })?;

        sync_dir(db.installed_dir()).map_err(|e| {
            format!(
                "Couldn't sync '{}': {}",
                db.installed_dir().display(),
                e
            )
        })?;
    }

    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|e| {
            format!(
                "Couldn't remove database stage '{}': {}",
                stage.display(),
                e
            )
        })?;
    }

    for action in &actions {
        if let Some(parent) = action.target.parent() {
            let _ = sync_dir(parent);
        }
    }

    let _ = sync_dir(txn_dir);

    fs::remove_dir_all(txn_dir).map_err(|e| {
        format!(
            "Couldn't remove transaction '{}': {}",
            txn_dir.display(),
            e
        )
    })?;

    Ok(())
}

fn transaction_is_empty(txn_dir: &Path) -> bool {
    match fs::read_dir(txn_dir) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => false,
    }
}

fn recover_legacy_backup(
    db: &Database,
    path: &Path,
    name: &str,
) -> Result<(), String> {
    let suffix = name.strip_prefix(".backup-").unwrap_or(name);
    let (pkg, _pid) = suffix.rsplit_once('-').ok_or_else(|| {
        format!("Unrecognized backup directory '{}'", path.display())
    })?;

    let final_dir = db.installed_dir().join(pkg);

    if final_dir.exists() {
        fs::remove_dir_all(path).map_err(|e| {
            format!(
                "Couldn't remove stale database backup '{}': {}",
                path.display(),
                e
            )
        })?;
    } else {
        fs::rename(path, &final_dir).map_err(|e| {
            format!(
                "Couldn't restore database backup '{}' to '{}': {}",
                path.display(),
                final_dir.display(),
                e
            )
        })?;

        sync_dir(db.installed_dir()).map_err(|e| {
            format!(
                "Couldn't sync '{}': {}",
                db.installed_dir().display(),
                e
            )
        })?;
    }

    Ok(())
}
