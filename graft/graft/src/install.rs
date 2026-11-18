use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::build::handle_build_all_targets;
use crate::config::RuntimeConfig;

pub fn handle_install_all_targets(config: &RuntimeConfig) -> Result<(), String> {
    let installation_paths = handle_build_all_targets(config, true)?;
    for p in installation_paths {
        install_package(&config.root, &p).map_err(|_| "Failed to install package contents located at path {p}")?
    } 
    Ok(())
}


pub fn install_package(
    target_root: &PathBuf,
    package_dest: &PathBuf,
) -> io::Result<()> {
    fn copy_dir(
        source: &Path,
        target_root: &Path,
        package_dest: &Path,
    ) -> io::Result<()> {
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let source_path = entry.path();

            let relative_path = source_path
                .strip_prefix(package_dest)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;

            let target_path = target_root.join(relative_path);

            if entry.file_type()?.is_dir() {
                fs::create_dir_all(&target_path)?;
                copy_dir(&source_path, target_root, package_dest)?;
            } else if entry.file_type()?.is_file() {
                if let Some(parent) = target_path.parent() {
                    fs::create_dir_all(parent)?;
                }

                fs::copy(&source_path, &target_path)?;
            }
        }

        Ok(())
    }

    fs::create_dir_all(target_root)?;

    copy_dir(package_dest.as_path(), target_root.as_path(), package_dest.as_path())
}
