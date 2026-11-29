use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use crate::config::RuntimeConfig;
use crate::db::Database;
use crate::db::FileKind;
use crate::db::InstalledPackage;
use crate::db::TrackedFile;
use crate::db::{escape_str, unescape_str};
use crate::journal;
use crate::ui;

use crate::journal::Journal;

#[derive(Debug, Clone)]
pub struct FileAction {
    pub(crate) target: PathBuf,
    pub(crate) backup: Option<PathBuf>,
    pub(crate) installed_kind: FileKind,
}

#[derive(Debug)]
struct AppliedInstall {
    files: Vec<TrackedFile>,
    actions: Vec<FileAction>,
}

#[derive(Debug, Clone)]
struct PlannedFile {
    relative_path: PathBuf,
    kind: FileKind,
    sha256: Option<String>
}

fn ordered_plan(planned: &[PlannedFile]) -> Vec<&PlannedFile> {
    let mut items: Vec<&PlannedFile> = planned.iter().collect();

    items.sort_by(|a, b| {
        let a_dir = a.kind == FileKind::Directory;
        let b_dir = b.kind == FileKind::Directory;

        b_dir
            .cmp(&a_dir)
            .then_with(|| {
                a.relative_path
                    .components()
                    .count()
                    .cmp(&b.relative_path.components().count())
            })
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });

    items
}

fn plan_paths(package_dest: &Path) -> io::Result<Vec<PlannedFile>> {
    let mut planned = Vec::new();
    walk_package(package_dest, package_dest, &mut planned)?;
    Ok(planned)
}



fn walk_package(source: &Path, package_dest: &Path, out: &mut Vec<PlannedFile>) -> io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let path = entry.path();

        let relative_path = path
            .strip_prefix(package_dest)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?
            .to_path_buf();

        let kind = if file_type.is_symlink() {
            FileKind::Symlink
        } else if file_type.is_dir() {
            FileKind::Directory
        } else if file_type.is_file() {
            FileKind::Regular
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "unsuported file type {:?} at '{}'",
                    file_type,
                    path.display()
                ),
            ));
        };

        let sha256 = if kind == FileKind::Regular {
            Some(
                sha256_file(&path)
                    .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?,
            )
        } else{
            None
        };

        out.push(PlannedFile {
            relative_path,
            kind,
            sha256
        });
        if file_type.is_dir() {
            walk_package(&path, package_dest, out)?;
        }
    }
    Ok(())
}

pub fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

pub fn sync_parent(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    sync_dir(parent)
}


fn validate_relative_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Empty relative path".to_string());
    }

    if path.to_string_lossy().contains('\0') {
        return Err(format!("Path '{}' contains a NULL byte", path.display()));
    }

    for c in path.components() {
        match c {
            std::path::Component::Normal(_) => {}
            std::path::Component::CurDir => {
                return Err(format!("Path '{}' contains '.'", path.display()));
            }
            std::path::Component::ParentDir => {
                return Err(format!("Path '{}' contains '..'", path.display()));
            }
            std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                return Err(format!("Path '{}' is absolute", path.display()));
            }
        }
    }

    Ok(())
}

fn is_protected_path(relative: &Path, extra: &[PathBuf]) -> bool {
    const SYSTEM: &[&str] = &[
        "usr", "etc", "bin", "sbin", "lib", "lib64", "boot", "dev", "proc", "sys", "run",
    ];

    let blocks_system = |protected: &Path| relative == protected || protected.starts_with(relative);

    let blocks_extra =
        |protected: &Path| relative.starts_with(protected) || protected.starts_with(relative);

    SYSTEM.iter().any(|p| blocks_system(Path::new(p))) || extra.iter().any(|p| blocks_extra(p))
}

fn check_within_root(canon_root: &Path, target_root: &Path, relative: &Path) -> Result<(), String> {
    let target = target_root.join(relative);
    let mut ancestor = target.as_path();

    let existing = loop {
        match fs::symlink_metadata(ancestor) {
            Ok(_) => break ancestor,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                ancestor = ancestor
                    .parent()
                    .ok_or_else(|| format!("no existing ancestor for '{}'", target.display()))?;
            }
            Err(e) => {
                return Err(format!("couldn't inspect '{}': {}", ancestor.display(), e));
            }
        }
    };

    let canonical = fs::canonicalize(existing)
        .map_err(|e| format!("couldn't canonicalize '{}': {}", existing.display(), e))?;

    if !canonical.starts_with(canon_root) {
        return Err(format!(
            "'{}' resolves outside the target root (via '{}')",
            relative.display(),
            canonical.display()
        ));
    }

    Ok(())
}

fn check_conflicts(
    planned: &[PlannedFile],
    owners: &HashMap<PathBuf, String>,
    protected: &[PathBuf],
    target_root: &Path,
    pkg_name: &str,
    force: bool,
) -> Result<(), String> {
    let canon_root = fs::canonicalize(target_root).map_err(|e| {
        format!(
            "Couldn't canonicalize target root '{}': {}",
            target_root.display(),
            e
        )
    })?;

    let mut errors = Vec::new();

    for item in planned {
        if let Err(e) = validate_relative_path(item.relative_path.as_path()) {
            errors.push(e);
            continue;
        }

        if let Err(e) = check_within_root(
            canon_root.as_path(),
            target_root,
            item.relative_path.as_path(),
        ) {
            errors.push(e);
            continue;
        }

        if item.kind != FileKind::Directory
            && is_protected_path(item.relative_path.as_path(), protected)
        {
            errors.push(format!(
                "refusing to install protected path '{}'",
                item.relative_path.display()
            ));
            continue;
        }

        let target = target_root.join(&item.relative_path);
        let existing = fs::symlink_metadata(&target).ok();

        if let Some(meta) = &existing {
            if item.kind == FileKind::Directory && !meta.is_dir() {
                errors.push(format!(
                    "'{}' exists but is not a directory. Refusing to replace it",
                    item.relative_path.display()
                ));
            } else if item.kind != FileKind::Directory && meta.is_dir() {
                errors.push(format!(
                    "'{}' is an existing directory. Refusing to replace it with a file",
                    item.relative_path.display()
                ));
            }
        }

        match owners.get(&item.relative_path) {
            Some(owner) if owner != pkg_name && !force => {
                errors.push(format!(
                    "'{}' is owned by package '{}' (use --force to overwrite)",
                    item.relative_path.display(),
                    owner
                ));
            }
            None if item.kind != FileKind::Directory => {
                let existing_is_dir = existing
                    .as_ref()
                    .map(|meta| meta.is_dir())
                    .unwrap_or(false);

                if existing.is_some() && !force && !existing_is_dir {
                    errors.push(format!(
                        "'{}' already exists and is not tracked by any package (use --force to overwrite)",
                        item.relative_path.display()
                    ));
                }
            }
            _ => {}
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

// TODO: Make this one process, pass in all files for speed.
fn sha256_file(path: &Path) -> Result<String, String> {
    let output = std::process::Command::new("sha256sum")
        .arg("--zero")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e|
                format!(
                    "Couldn't produce sha256 sum for {}: {}", path.display(), e
                )
            )?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "sha256sum failed for '{}': {}",
            path.display(),
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);

    let record = stdout.split('\0').next().unwrap_or("");
    let hash = record.split_whitespace().next().unwrap_or("");

    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "sha256sum returned an invalid hash for '{}'",
            path.display()
        ));
    }

    Ok(hash.to_ascii_lowercase())
}


pub fn install_package(
    target_root: &PathBuf,
    package_dest: &PathBuf,
    pkg: &InstalledPackage,
    db: &mut Database,
    force: bool,
) -> Result<usize, String> {
    ui::with_spinner(
        format!("Installing {} {}", pkg.name, pkg.version),
        || install_package_inner(target_root, package_dest, pkg, db, force),
    )
}

pub fn install_package_inner(
    target_root: &PathBuf,
    package_dest: &PathBuf,
    pkg: &InstalledPackage,
    db: &mut Database,
    force: bool,
) -> Result<usize, String> {
    fs::create_dir_all(target_root).map_err(|_| {
        format!(
            "Couldn't create directories utilized by package located at {:?}",
            target_root
        )
    })?;

    let planned = plan_paths(package_dest.as_path()).map_err(|e| {
        format!(
            "Couldn't scan package contents at {:?}: {}",
            package_dest, e
        )
    })?;

    let owners = db
        .file_owner_index()
        .map_err(|e| format!("Couldn't read package ownership index: {}", e))?;

    let additional_protected = db.protected_paths();

    check_conflicts(
        &planned,
        &owners,
        &additional_protected,
        target_root.as_path(),
        &pkg.name,
        force,
    )?;

    let graft_dirs = db
        .tracked_dirs()
        .map_err(|e| format!("Couldn't read tracked directories: {}", e))?;

    fs::create_dir_all(db.tmp_dir())
        .map_err(|e| format!("Couldn't create database temp directory: {}", e))?;

    let txn_dir = db
        .tmp_dir()
        .join(format!(".install-txn-{}", std::process::id()));

    if txn_dir.exists() {
        fs::remove_dir_all(&txn_dir).map_err(|e| {
            format!(
                "Couldn't clear old transaction directory '{}': {}",
                txn_dir.display(),
                e
            )
        })?;
    }

    fs::create_dir_all(&txn_dir).map_err(|e| {
        format!(
            "Couldn't create transaction directory '{}': {}",
            txn_dir.display(),
            e
        )
    })?;

    let mut journal = Journal::create(txn_dir.as_path(), &pkg.name)?;

    let applied = apply_install(
        &planned,
        package_dest.as_path(),
        target_root.as_path(),
        txn_dir.as_path(),
        &graft_dirs,
        &mut journal
    )?;

    let file_count = applied.files.len();

    match db.commit_install(pkg, &applied.files, txn_dir.as_path()) {
        Ok(()) => {
            let _ = fs::remove_dir_all(&txn_dir);
            Ok(file_count)
        }

        Err(e) => {
            let rollback_errors = rollback(&applied.actions);

            if rollback_errors.is_empty() {
                let _ = fs::remove_dir_all(&txn_dir);

                Err(format!(
                    "Failed to record package '{}' in database: {}; files rolled back",
                    pkg.name, e
                ))
            } else {
                Err(format!(
                    "Failed to record package '{}' in database: {}; rollback also failed: {}; backups kept in '{}'",
                    pkg.name,
                    e,
                    rollback_errors.join("; "),
                    txn_dir.display()
                ))
            }
        }
    }
}


fn temp_sibling(target: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(".graft-tmp-{}-{}", std::process::id(), n))
}



fn install_one(
    item: &PlannedFile,
    package_dest: &Path,
    target_root: &Path,
    txn_dir: &Path,
    graft_dirs: &HashSet<PathBuf>,
    actions: &mut Vec<FileAction>,
    files: &mut Vec<TrackedFile>,
    journal: &mut Journal
) -> Result<(), String> {
    let target = target_root.join(&item.relative_path);

    match item.kind {
        FileKind::Directory => {
            let existed = match fs::symlink_metadata(&target) {
                Ok(meta) if meta.is_dir() => true,

                Ok(_) => {
                    return Err(format!(
                        "refusing to replace non-directory '{}' with a directory",
                        target.display()
                    ));
                }

                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    
                    journal.record(FileKind::Directory, None, item.relative_path.as_path())?;

                    actions.push(FileAction {
                        target: target.clone(),
                        backup: None,
                        installed_kind: FileKind::Directory,
                    });

                    fs::create_dir(&target).map_err(|e| {
                        format!(
                            "Couldn't create directory '{}': {}",
                            target.display(),
                            e
                        )
                    })?;
                    sync_parent(target.as_path()).map_err(|e| {
                        format!(
                            "Couldn't sync directory '{}': {}",
                            target.display(),
                            e
                        )
                    })?;

                    false
                }

                Err(e) => {
                    return Err(format!(
                        "Couldn't inspect '{}': {}",
                        target.display(),
                        e
                    ));
                }
            };

            if !existed || graft_dirs.contains(&item.relative_path) {
                files.push(TrackedFile {
                    kind: FileKind::Directory,
                    sha256: None,
                    path: item.relative_path.clone(),
                });
            }
        }

        FileKind::Regular | FileKind::Symlink => {
            let existing = match fs::symlink_metadata(&target) {
                Ok(meta) if meta.is_dir() => {
                    return Err(format!(
                        "refusing to replace directory '{}' with a file",
                        target.display()
                    ));
                }
                Ok(_) => true,
                Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                Err(e) => {
                    return Err(format!(
                        "Couldn't inspect '{}': {}",
                        target.display(),
                        e
                    ));
                }
            };

            let backup = if existing {
                Some(txn_dir.join(format!("backup-{:04}", actions.len())))
            } else {
                None
            };

            journal.record(item.kind, backup.as_deref(), item.relative_path.as_path())?;

            if let Some(backup_path) = &backup {
                fs::rename(&target, backup_path).map_err(|e| {
                    format!(
                        "Couldn't move '{}' to backup '{}': {}",
                        target.display(),
                        backup_path.display(),
                        e
                    )
                })?;
            }

            actions.push(FileAction {
                target: target.clone(),
                backup: backup.clone(),
                installed_kind: item.kind,
            });

            if backup.is_some() {
                sync_dir(txn_dir).map_err(|e| {
                    format!(
                        "Couldn't sync transaction directory '{}': {}",
                        txn_dir.display(),
                        e
                    )
                })?;
            }

            let source = package_dest.join(&item.relative_path);
            let temp = temp_sibling(target.as_path());

            let result = if item.kind == FileKind::Symlink {
                let link_target = fs::read_link(&source).map_err(|e| {
                    format!(
                        "Couldn't read symlink '{}': {}",
                        source.display(),
                        e
                    )
                })?;

                std::os::unix::fs::symlink(&link_target, &temp)
                    .and_then(|_| fs::rename(&temp, &target))
                    .and_then(|_| sync_parent(target.as_path()))
            } else {
                fs::copy(&source, &temp)
                    .and_then(|_| File::open(&temp)?.sync_all())
                    .and_then(|_| fs::rename(&temp, &target))
                    .and_then(|_| sync_parent(target.as_path()))
            };

            if result.is_err() {
                let _ = fs::remove_file(&temp);
            }

            result.map_err(|e| {
                format!(
                    "Couldn't install '{}' from '{}': {}",
                    target.display(),
                    source.display(),
                    e
                )
            })?;

            files.push(TrackedFile {
                kind: item.kind,
                sha256: item.sha256.clone(),
                path: item.relative_path.clone(),
            });
        }
    }

    Ok(())
}

//TODO: if db temp and target are on different file systems, this will fail.
pub fn rollback(actions: &[FileAction]) -> Vec<String> {
    let mut errors = Vec::new();

    for action in actions.iter().rev() {
        let removal = match action.installed_kind {
            FileKind::Directory => fs::remove_dir(&action.target),
            FileKind::Regular | FileKind::Symlink => fs::remove_file(&action.target),
        };

        match removal {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                errors.push(format!(
                    "Couldn't remove '{}': {}",
                    action.target.display(),
                    e
                ));
            }
        }

        if let Some(backup) = &action.backup {
            if let Err(e) = fs::rename(backup, &action.target) {
                errors.push(format!(
                    "Couldn't restore backup '{}' to '{}': {}",
                    backup.display(),
                    action.target.display(),
                    e
                ));
            }
        }
    }

    errors
}

fn apply_install(
    planned: &[PlannedFile],
    package_dest: &Path,
    target_root: &Path,
    txn_dir: &Path,
    graft_dirs: &HashSet<PathBuf>,
    journal: &mut Journal
) -> Result<AppliedInstall, String> {
    let ordered = ordered_plan(planned);

    let mut actions = Vec::new();
    let mut files = Vec::new();

    for item in ordered {
        if let Err(e) = install_one(
            item,
            package_dest,
            target_root,
            txn_dir,
            graft_dirs,
            &mut actions,
            &mut files,
            journal
        ) {
            let rollback_errors = rollback(&actions);

            if rollback_errors.is_empty() {
                let _ = fs::remove_dir_all(txn_dir);

                return Err(format!(
                    "Install failed: {}; changes rolled back",
                    e
                ));
            }

            return Err(format!(
                "Install failed: {}; rollback also failed: {}; backups kept in '{}'",
                e,
                rollback_errors.join("; "),
                txn_dir.display()
            ));
        }
    }

    Ok(AppliedInstall { files, actions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn temp_root(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("graft-install-test-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_unsafe_paths() {
        assert!(validate_relative_path(Path::new("../etc/passwd")).is_err());
        assert!(validate_relative_path(Path::new("/etc/passwd")).is_err());
        assert!(validate_relative_path(Path::new("./usr/bin")).is_err());
        assert!(validate_relative_path(Path::new("usr/bin")).is_ok());
    }

    #[test]
    fn protected_blocks_ancestors_but_allows_descendants() {
        assert!(is_protected_path(Path::new("usr"), &[]));
        assert!(!is_protected_path(Path::new("usr/bin"), &[]));

        let db_path = PathBuf::from("var/cache/graft/db/installed");
        assert!(is_protected_path(Path::new("var"), &[db_path.clone()]));
        assert!(is_protected_path(
            Path::new("var/cache/graft/db/installed/foo"),
            &[db_path]
        ));
    }

    #[test]
    fn detects_other_package_conflict() {
        let root = temp_root("conflict");

        let planned = vec![PlannedFile {
            relative_path: PathBuf::from("opt/tool/bin"),
            kind: FileKind::Regular,
            sha256: None
        }];

        let mut owners = HashMap::new();
        owners.insert(PathBuf::from("opt/tool/bin"), "other".to_string());

        let err =
            check_conflicts(&planned, &owners, &[], root.as_path(), "mine", false).unwrap_err();

        assert!(err.contains("owned by package 'other'"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn force_allows_package_conflict() {
        let root = temp_root("force");

        let planned = vec![PlannedFile {
            relative_path: PathBuf::from("opt/tool/bin"),
            kind: FileKind::Regular,
            sha256: None
        }];

        let mut owners = HashMap::new();
        owners.insert(PathBuf::from("opt/tool/bin"), "other".to_string());

        assert!(check_conflicts(&planned, &owners, &[], &root, "mine", true).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_untracked_existing_file_without_force() {
        let root = temp_root("untracked");
        fs::create_dir_all(root.join("opt/tool")).unwrap();
        fs::write(root.join("opt/tool/bin"), b"user file").unwrap();

        let planned = vec![PlannedFile {
            relative_path: PathBuf::from("opt/tool/bin"),
            kind: FileKind::Regular,
            sha256: None
        }];

        let err = check_conflicts(
            &planned,
            &HashMap::new(),
            &[],
            root.as_path(),
            "mine",
            false,
        )
        .unwrap_err();

        assert!(err.contains("not tracked by any package"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_symlink_escape() {
        let root = temp_root("escape");
        let outside = temp_root("outside");

        std::os::unix::fs::symlink(&outside, root.join("opt")).unwrap();

        let err = check_within_root(
            &fs::canonicalize(&root).unwrap(),
            root.as_path(),
            Path::new("opt/tool/bin"),
        )
        .unwrap_err();

        assert!(err.contains("resolves outside"));
        assert!(err.contains("opt/tool/bin"));
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

#[test]
fn hashes_known_content() {
    let dir = temp_root("hash");
    let file = dir.join("abc.txt");
    fs::write(&file, b"abc").unwrap();

    let hash = sha256_file(&file).unwrap();

    assert_eq!(
        hash,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn hashes_filename_with_newline() {
    let dir = temp_root("weird");
    let file = dir.join("weird\nname");
    fs::write(&file, b"abc").unwrap();

    assert_eq!(
        sha256_file(&file).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan_records_hash_for_regular_files_only() {
    let dir = temp_root("plan-hash");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/file.txt"), b"abc").unwrap();
    std::os::unix::fs::symlink("file.txt", dir.join("sub/link")).unwrap();

    let planned = plan_paths(dir.as_path()).unwrap();

    let file = planned
        .iter()
        .find(|p| p.relative_path == Path::new("sub/file.txt"))
        .unwrap();
    assert_eq!(
        file.sha256.as_deref(),
        Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );

    let link = planned
        .iter()
        .find(|p| p.relative_path == Path::new("sub/link"))
        .unwrap();
    assert_eq!(link.sha256, None);

    let sub = planned
        .iter()
        .find(|p| p.relative_path == Path::new("sub"))
        .unwrap();
    assert_eq!(sub.sha256, None);

    let _ = fs::remove_dir_all(&dir);
}



#[test]
fn rollback_removes_created_file() {
    let root = temp_root("rb-created-file");
    let target = root.join("opt/tool/bin");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"new").unwrap();

    let actions = vec![FileAction {
        target: target.clone(),
        backup: None,
        installed_kind: FileKind::Regular,
    }];

    assert!(rollback(&actions).is_empty());
    assert!(!target.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rollback_restores_backup() {
    let root = temp_root("rb-restore");
    let txn = root.join("txn");
    fs::create_dir_all(&txn).unwrap();

    let target = root.join("opt/tool/bin");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, b"new").unwrap();

    let backup = txn.join("backup-0000");
    fs::write(&backup, b"old").unwrap();

    let actions = vec![FileAction {
        target: target.clone(),
        backup: Some(backup.clone()),
        installed_kind: FileKind::Regular,
    }];

    assert!(rollback(&actions).is_empty());
    assert_eq!(fs::read(&target).unwrap(), b"old");
    assert!(!backup.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rollback_removes_created_directory() {
    let root = temp_root("rb-dir");
    let target = root.join("opt/tool");
    fs::create_dir_all(&target).unwrap();

    let actions = vec![FileAction {
        target: target.clone(),
        backup: None,
        installed_kind: FileKind::Directory,
    }];

    assert!(rollback(&actions).is_empty());
    assert!(!target.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rollback_restores_file_replaced_by_directory() {
    let root = temp_root("rb-dir-over-file");
    let txn = root.join("txn");
    fs::create_dir_all(&txn).unwrap();

    let target = root.join("opt/tool");
    fs::create_dir_all(&target).unwrap();

    let backup = txn.join("backup-0000");
    fs::write(&backup, b"old file").unwrap();

    let actions = vec![FileAction {
        target: target.clone(),
        backup: Some(backup.clone()),
        installed_kind: FileKind::Directory,
    }];

    assert!(rollback(&actions).is_empty());
    assert_eq!(fs::read(&target).unwrap(), b"old file");
    assert!(!backup.exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn apply_install_writes_files_and_records_hashes() {
    let pkg = temp_root("apply-pkg");
    let root = temp_root("apply-root");
    let txn = temp_root("apply-txn");

    fs::create_dir_all(pkg.join("opt/tool")).unwrap();
    fs::write(pkg.join("opt/tool/bin"), b"abc").unwrap();

    let planned = plan_paths(pkg.as_path()).unwrap();
    let mut journal = Journal::create(txn.as_path(), "demo").unwrap();

    let applied = apply_install(
        &planned,
        pkg.as_path(),
        root.as_path(),
        txn.as_path(),
        &HashSet::new(),
        &mut journal,
    )
    .unwrap();

    assert_eq!(fs::read(root.join("opt/tool/bin")).unwrap(), b"abc");

    assert!(applied.files.iter().any(|f| {
        f.path == Path::new("opt/tool/bin")
            && f.sha256.as_deref()
                == Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    }));

    drop(journal);

    let _ = fs::remove_dir_all(&pkg);
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&txn);
}

#[test]
fn rejects_file_over_existing_directory() {
    let root = temp_root("file-over-dir");
    fs::create_dir_all(root.join("opt/tool/bin")).unwrap();

    let planned = vec![PlannedFile {
        relative_path: PathBuf::from("opt/tool/bin"),
        kind: FileKind::Regular,
        sha256: None,
    }];

    let err = check_conflicts(
        &planned,
        &HashMap::new(),
        &[],
        root.as_path(),
        "mine",
        true,
    )
    .unwrap_err();

    assert!(err.contains("existing directory"));

    let _ = fs::remove_dir_all(&root);

}



#[test]
fn directory_over_file_is_always_rejected() {
    let root = temp_root("dir-over-file");
    fs::create_dir_all(root.join("opt/tool")).unwrap();
    fs::write(root.join("opt/tool/bin"), b"x").unwrap();

    let planned = vec![PlannedFile {
        relative_path: PathBuf::from("opt/tool/bin"),
        kind: FileKind::Directory,
        sha256: None,
    }];

    for force in [false, true] {
        let err = check_conflicts(
            &planned,
            &HashMap::new(),
            &[],
            root.as_path(),
            "mine",
            force,
        )
        .unwrap_err();

        assert!(err.contains("not a directory"));
    }

    let _ = fs::remove_dir_all(&root);
}







}
