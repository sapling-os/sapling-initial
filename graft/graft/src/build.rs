use crate::args::Command;
use crate::build;
use crate::pkg_fetch::{fetch_sources, resolve_package_version, FetchOptions, VersionProvider};
use crate::scion::{PackageVersion, ScionFile, SemanticVersion};
use crate::config::RuntimeConfig;
use crate::db::{Database, InstalledPackage, InstallReason};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::ffi::OsStr;
use std::process::Command as ProcessCommand;

const FILE_EXTENSION: &str = "scion";

pub fn handle_build_and_install_all_targets(config: &RuntimeConfig, install_deps: bool, install_pkgs: bool) -> Result<(), String> {
    let targets: &Vec<String> = match &config.command {
        Command::Sync{syncfile} => None,
        Command::Query(_) => None,
        Command::Remove{targets} => None,

        Command::Build{targets} => Some(targets),
        Command::Install{targets} => Some(targets)
    }.ok_or_else(|| "`handle_build_all_targets` couldn't process command in RuntimeConfig".to_string())?;

    let mut version_provider = crate::pkg_fetch::NetworkVersionProvider::default();
    let mut db = crate::db::Database::open(config.root.as_path(), config.db_directory.as_path());
    
    for target in targets {
        println!("Building {}:", target);
        if db.is_installed(&target) && !config.force { continue }

        let target_scion_file: ScionFile = get_scion_file_from_name(config, target)?;

        let (deps_to_build, post_build_rebuilds) = if config.no_deps {
            (Vec::new(), Vec::new())
        } else {
            crate::deps::resolve(config, &target_scion_file, &db, &mut version_provider)?
        };

        if deps_to_build.len() > 0 {
            if !install_deps {return Err(format!("Package {} requires dependencies that aren't installed, and --no-deps is not enabled.", target))}
        }
        
        for (i, build_stage) in deps_to_build.iter().enumerate() {
            if config.verbose { println!("Building Dependencies Stage {}", (i+1)) }
            
            for (j, dep) in build_stage.iter().enumerate() {
                if config.verbose { println!("\t{}: Building Dependency {}", (j+1), dep.name) }
                let dep_scion_file = get_scion_file_from_name(config, &dep.name)?;
                let (dep_prereqs, dep_post_comp_rebuilds) = crate::deps::resolve(config, &dep_scion_file, &db, &mut version_provider)?;
                if dep_prereqs.len() != 0 { return Err(format!("Dependency {} has prerequisites that weren't built:\n{:?}", dep.name, dep_prereqs))}
                
                let (src_dir, output_dir) = construct_temp_env(config, &dep.name)?; 
                
                let package_version = match dep.version {
                    PackageVersion::Exact(ref semantic_version) => {fetch_sources(&dep_scion_file, semantic_version, config.root.as_path(), src_dir.as_path(), &FetchOptions::default())?; semantic_version.clone()},
                    _ => { return Err(format!("Couldn't fetch source for {:?}, version found to be non-exact.", dep)) }
                };

                // TODO: checksum verification between scion file and sources computed checksum
               

                let installed = installed_package_from_scion(
                    &dep_scion_file,
                    package_version,
                    InstallReason::Dependency,
                );

                build_scion_pkg(dep_scion_file, &mut db, src_dir, output_dir.clone(), config)?;
                println!("  Installing Dependency {}.", dep.name);
                crate::install::install_package(&config.root, &output_dir, &installed, &mut db).map_err(|_| "Failed to install dependency contents located at path {output_dir}")?
            } 
        }

        println!("\nBuilding Package {}",target);
        let (src_dir, output_dir) = construct_temp_env(config, &target)?; 

        let semantic_version = resolve_package_version(&target, &target_scion_file, &mut version_provider)?;
        let _sources = fetch_sources(&target_scion_file, &semantic_version, config.root.as_path(), src_dir.as_path(), &FetchOptions::default())?;

        let installed_target = installed_package_from_scion(
            &target_scion_file,
            semantic_version,
            InstallReason::Explicit,
        );
        build_scion_pkg(target_scion_file, &mut db, src_dir, output_dir.clone(), config)?;
        if install_pkgs {
            println!("\nInstalling Package {}",target);
            crate::install::install_package(&config.root, &output_dir, &installed_target, &mut db).map_err(|_| "Failed to install dependency contents located at path {output_dir}")?;

            // TODO: Refactory out this logic because it's literally copy and pasted with one name
            // change 
            for (i, rebuild_stage) in post_build_rebuilds.iter().enumerate() {
                if config.verbose { println!("Building Dependencies Stage {}", (i+1)) }
                
                for (j, dep) in rebuild_stage.iter().enumerate() {
                    if config.verbose { println!("\t{}: Rebuilding Dependency {}", (j+1), dep.name) }
                    let dep_scion_file = get_scion_file_from_name(config, &dep.name)?;
                    let (dep_prereqs, dep_post_comp_rebuilds) = crate::deps::resolve(config, &dep_scion_file, &db, &mut version_provider)?;
                    if dep_prereqs.len() != 0 { return Err(format!("Dependency {} has prerequisites that weren't built:\n{:?}", dep.name, dep_prereqs))}
                    
                    let (src_dir, output_dir) = construct_temp_env(config, &dep.name)?; 
                    
                    let package_version = match dep.version {
                        PackageVersion::Exact(ref semantic_version) => {fetch_sources(&dep_scion_file, semantic_version, config.root.as_path(), src_dir.as_path(), &FetchOptions::default())?; semantic_version.clone()},
                        _ => { return Err(format!("Couldn't fetch source for {:?}, version found to be non-exact.", dep)) }
                    };

                    // TODO: checksum verification between scion file and sources computed checksum
                   

                    let installed = installed_package_from_scion(
                        &dep_scion_file,
                        package_version,
                        InstallReason::Dependency,
                    );

                    build_scion_pkg(dep_scion_file, &mut db, src_dir, output_dir.clone(), config)?;
                    println!("  Installing Dependency {}.", dep.name);
                    crate::install::install_package(&config.root, &output_dir, &installed, &mut db).map_err(|_| "Failed to reinstall dependency contents located at path {output_dir}")?
                } 
            }
        } else if post_build_rebuilds.len() > 0 {
            println!("WARNING: Couldn't rebuild depenencies - package {target} wasn't installed");
        }

    }
    Ok(())
}

pub fn get_scion_file_from_name(config: &RuntimeConfig, pkg: &String) -> Result<ScionFile, String> {
    
    let scions_path = config.root.join(config.scion_directory.clone());
    let target = format!("{}.{}", pkg, FILE_EXTENSION);
    let build_file_path: PathBuf = resolve_scion_path(scions_path.as_path(), pkg).map_err(|_| format!("Couldn't find scion file for pkg '{}'", pkg))?;
    let scion_file_text = std::fs::read_to_string(build_file_path).map_err(|_| format!("Couldn't read scion file for pkg '{}'", pkg))?;

    Ok(crate::scion::parse_scion(&scion_file_text).map_err(|e| format!("Failed to parse scion file for pkg '{}' with error:\n{}", pkg, e))?)
}

pub fn resolve_scion_path(scions_path: &Path, pkg: &String) -> io::Result<PathBuf> {
    let target_name = format!("{}.scion", pkg);
    let mut matches = Vec::new();

    collect_matching_files(scions_path, OsStr::new(&target_name), &mut matches)?;

    match matches.len() {
        0 => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Package '{}' not found in {}", target_name, scions_path.display()),
        )),
        1 => Ok(matches.pop().unwrap()),
        _ => prompt_selection(matches),
    }
}

fn collect_matching_files(dir: &Path, target_name: &OsStr, results: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_matching_files(&path, target_name, results)?;
        } else if path.is_file() && path.file_name() == Some(target_name) {
            results.push(path);
        }
    }
    Ok(())
}

fn prompt_selection(mut options: Vec<PathBuf>) -> io::Result<PathBuf> {
    println!("Multiple matching packages found:");
    for (i, path) in options.iter().enumerate() {
        println!("  [{}] {}", i + 1, path.display());
    }

    let stdin = io::stdin();
    let mut input = String::new();

    loop {
        print!("Select a package (1-{}): ", options.len());
        io::stdout().flush()?;

        input.clear();
        if stdin.read_line(&mut input)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Input closed before a selection was made",
            ));
        }

        if let Ok(choice) = input.trim().parse::<usize>() {
            if (1..=options.len()).contains(&choice) {
                return Ok(options.swap_remove(choice - 1));
            }
        }

        println!("Invalid selection. Enter a number between 1 and {}.", options.len());
    }
}

fn construct_temp_env(config: &RuntimeConfig, pkg_name: &String) -> Result<(PathBuf, PathBuf), String> {
    let package_dir = config.root.join("tmp").join(pkg_name);

    let src_dir = package_dir.join("src");
    let dest_dir = package_dir.join("dest");

    fs::create_dir_all(&src_dir).map_err(|e| format!("Failed to create src directory: {e}"))?;

    fs::create_dir_all(&dest_dir).map_err(|e| format!("Failed to create dest directory: {e}"))?;

    Ok((src_dir, dest_dir))

}

fn installed_package_from_scion(
    scion: &ScionFile,
    version: SemanticVersion,
    reason: InstallReason,
) -> InstalledPackage {
    InstalledPackage {
        name: scion.metadata.name.clone(),
        version,
        description: scion.metadata.description.clone(),
        website: scion.metadata.website.clone(),
        license: scion.metadata.license.clone(),
        reason,
        deps: scion.deps.clone(),
        installed_at: crate::db::now_unix(),
    }
}


pub fn build_scion_pkg(
    pkgfile: ScionFile,
    _db: &mut Database,
    src_dir: PathBuf,
    output_dir: PathBuf,
    config: &RuntimeConfig,
) -> Result<(), String> {
    if pkgfile.prep_cmds.is_empty()
        && pkgfile.build_cmds.is_empty()
        && pkgfile.install_cmds.is_empty()
    {
        return Ok(());
    }

    let src_dir = fs::canonicalize(&src_dir)
        .map_err(|e| format!("failed to canonicalize '{}': {}", src_dir.display(), e))?;
    let output_dir = fs::canonicalize(&output_dir)
        .map_err(|e| format!("failed to canonicalize '{}': {}", output_dir.display(), e))?;
    let package_dir = src_dir
        .parent()
        .ok_or_else(|| format!("source directory '{}' has no parent", src_dir.display()))?
        .to_path_buf();

    let script = command_script(&pkgfile, config.verbose);
    let pkg_name = &pkgfile.metadata.name;

    if bubblewrap_available() {
        run_with_bubblewrap(pkg_name, &package_dir, &script)?;
    } else if config.force {
        eprintln!(
            "WARNING: bubblewrap ('bwrap') was not found; running build commands for '{}' without a sandbox because --force is set. Absolute paths such as /dest target the host filesystem.",
            pkg_name
        );
        run_without_bubblewrap(pkg_name, &src_dir, &output_dir, &script)?;
    } else {
        return Err(format!(
            "bubblewrap ('bwrap') was not found; refusing to run unsandboxed build commands for '{}'. Re-run with --force to override.",
            pkg_name
        ));
    }

    Ok(())
}

fn command_script(pkgfile: &ScionFile, verbose: bool) -> String {
    let mut script = String::from("set -e\n");

    if verbose {
        script.push_str("set -x\n");
    }

    for commands in [&pkgfile.prep_cmds, &pkgfile.build_cmds, &pkgfile.install_cmds] {
        for command in commands {
            script.push_str(command);
            script.push('\n');
        }
    }

    script
}

fn bubblewrap_available() -> bool {
    ProcessCommand::new("bwrap")
        .arg("--version")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn run_with_bubblewrap(
    pkg_name: &str,
    package_dir: &Path,
    script: &str,
) -> Result<(), String> {
    let mut command = ProcessCommand::new("bwrap");

    command
        .arg("--die-with-parent")
        .arg("--unshare-user")
        .arg("--uid")
        .arg("0")
        .arg("--gid")
        .arg("0")
        .arg("--unshare-pid")
        .arg("--unshare-uts")
        .arg("--unshare-ipc")
        .arg("--unshare-net")
        .arg("--bind")
        .arg(package_dir)
        .arg("/");

    for path in [
        "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/host", "/nix", "/opt",
    ] {
        add_ro_bind_if_exists(&mut command, path);
    }

    command
        .arg("--proc")
        .arg("/proc")
        .arg("--dev")
        .arg("/dev")
        .arg("--tmpfs")
        .arg("/tmp")
        .arg("--setenv")
        .arg("GRAFT_DEST")
        .arg("/dest")
        .arg("--setenv")
        .arg("HOME")
        .arg("/tmp")
        .arg("--setenv")
        .arg("TMPDIR")
        .arg("/tmp")
        .arg("--setenv")
        .arg("PATH")
        .arg("/host/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin")
        .arg("--chdir")
        .arg("/src")
        .arg("/bin/sh")
        .arg("-c")
        .arg(script);

    let status = command
        .status()
        .map_err(|e| format!("failed to run bubblewrap for '{}': {}", pkg_name, e))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "build commands for '{}' failed inside bubblewrap with {}",
            pkg_name, status
        ))
    }
}

fn run_without_bubblewrap(
    pkg_name: &str,
    src_dir: &Path,
    output_dir: &Path,
    script: &str,
) -> Result<(), String> {
    let status = ProcessCommand::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .current_dir(src_dir)
        .env("GRAFT_DEST", output_dir)
        .env("TMPDIR", "/tmp")
        .status()
        .map_err(|e| format!("failed to run build commands for '{}': {}", pkg_name, e))?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "build commands for '{}' failed with {}",
            pkg_name, status
        ))
    }
}

fn add_ro_bind_if_exists(command: &mut ProcessCommand, dest: &str) {
    let path = Path::new(dest);

    if path.exists() {
        let source = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        command.arg("--ro-bind").arg(source).arg(dest);
    }

}
