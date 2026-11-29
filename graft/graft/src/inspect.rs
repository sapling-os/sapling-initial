use crate::args::Command;
use crate::build::get_graft_file_from_name;
use crate::build::get_graft_file_path_from_name;
use crate::config::RuntimeConfig;
use crate::graft::{Dependency, GraftFile};
use crate::pkg_fetch::{NetworkVersionProvider, VersionProvider, resolve_package_version};

use std::fs;
use std::io;
use std::path::Path;

pub fn handle_avail(config: &RuntimeConfig) -> Result<(), String> {
    let db = crate::db::Database::open(config.root.as_path(), config.db_directory.as_path());
    let valid_pkgs: Vec<String> = get_file_stems(config.graft_directory.as_path(), ".graft")
        .map_err(|e| format!("Couldn't scan graft directory for .graft files: {}", e))?
        .into_iter()
        .filter(|n| !db.is_installed(n))
        .collect();

    print_targets(config, &valid_pkgs, false)
}

pub fn handle_inspect(config: &RuntimeConfig) -> Result<(), String> {
    let targets = match &config.command {
        Command::Inspect { targets } => targets,
        _ => return Err("Called handle_remove with non-remove command.".to_string()),
    };

    print_targets(config, targets, true)
}

fn print_targets(
    config: &RuntimeConfig,
    targets: &Vec<String>,
    print_path: bool,
) -> Result<(), String> {
    let mut vp = NetworkVersionProvider::new();
    println!("==================================\n");
    for (i, t) in targets.iter().enumerate() {
        let t_s_file = get_graft_file_from_name(config, t)?;
        print_file_to_inspect(config, t_s_file, &mut vp, print_path)?;
        print!("\n")
    }
    println!("==================================");
    Ok(())
}

fn print_file_to_inspect(
    config: &RuntimeConfig,
    file: GraftFile,
    vp: &mut dyn VersionProvider,
    print_path: bool,
) -> Result<(), String> {
    let semver = resolve_package_version(&file.metadata.name, &file, vp)?;
    println!("{} v{}", file.metadata.name, semver);
    print_deps(config, &file.deps, vp)?;
    if file.make_deps.len() > 0 {
        println!("\nBuild Dependencies");
        print_deps(config, &file.make_deps, vp)?;
    }
    if file.bootstrap_deps.len() > 0 {
        println!("\nBootstrap Dependencies");
        print_deps(config, &file.make_deps, vp)?;
    }
    if print_path {
        let path = get_graft_file_path_from_name(config, &file.metadata.name)?;
        println!("File located at {:?}", path);
    }

    Ok(())
}

fn print_deps(
    config: &RuntimeConfig,
    deps: &Vec<Dependency>,
    vp: &mut dyn VersionProvider,
) -> Result<(), String> {
    for (i, d) in deps.iter().enumerate() {
        if i < deps.len() - 1 {
            print!("├─ ");
        } else {
            print!("└─ ");
        }
        let dep_file = get_graft_file_from_name(config, &d.name)?;
        let dep_semver = resolve_package_version(&d.name, &dep_file, vp)?;
        println!("{} v{}", d.name, dep_semver);
    }
    Ok(())
}

pub fn get_file_stems(dir: &Path, ext: &str) -> io::Result<Vec<String>> {
    let ext = ext.trim_start_matches('.');
    let mut stems = Vec::new();

    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some(ext) {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                stems.push(stem.to_owned());
            }
        }
    }

    Ok(stems)
}
