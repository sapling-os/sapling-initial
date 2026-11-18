use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::RuntimeConfig;
use crate::db::Database;
use crate::db::InstalledPackage;
use crate::db::TrackedFile;
use crate::db::FileKind;

pub fn install_package(
    target_root: &PathBuf,
    package_dest: &PathBuf,
    pkg: &InstalledPackage,
    db: &mut Database
) -> Result<(), String> {

    fs::create_dir_all(target_root).map_err(|_| format!("Couldn't create directories utilized by package located at {:?}", target_root))?;
   
    
    let graft_dirs = db
        .tracked_dirs()
        .map_err(|e| format!("Couldn't read tracked directories: {}", e))?;

    let files = copy_dir(package_dest.as_path(), target_root.as_path(), package_dest.as_path(), &graft_dirs).map_err(|_| format!("Failed to copy dependency contents located at path {:?}", target_root))?;
    db.commit_install(pkg, &files).map_err(|e| format!("Failed to record package '{}': {}", pkg.name, e))?;
    Ok(())
}   


fn copy_dir(
    source: &Path,
    target_root: &Path,
    package_dest: &Path,
    graft_dirs: &HashSet<PathBuf>,
) -> io::Result<Vec<TrackedFile>> {
    let mut tracked = Vec::new();

    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let source_path = entry.path();

        let relative_path = source_path
            .strip_prefix(package_dest)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?
            .to_path_buf();

        let target_path = target_root.join(&relative_path);

        if file_type.is_dir() {
            let existed = target_path.exists();
            fs::create_dir_all(&target_path)?;

            if !existed || graft_dirs.contains(&relative_path) {
                tracked.push(TrackedFile {
                    kind: FileKind::Directory,
                    sha256: None,
                    path: relative_path.clone(),
                });
            }

            tracked.extend(copy_dir(
                &source_path,
                target_root,
                package_dest,
                graft_dirs,
            )?);
        } else if file_type.is_file() {
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent)?;
            }

            fs::copy(&source_path, &target_path)?;

            tracked.push(TrackedFile {
                kind: FileKind::Regular,
                sha256: None,
                path: relative_path,
            });
        }
    }

    Ok(tracked)
}
