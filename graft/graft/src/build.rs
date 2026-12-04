use crate::args::Command;
use crate::build;
use crate::config::RuntimeConfig;
use crate::db::{Database, InstallReason, InstalledPackage};
use crate::graft::{GraftFile, PackageVersion, SemanticVersion, Dependency};
use crate::pkg_fetch::{FetchOptions, VersionProvider, fetch_sources, resolve_package_version};
use crate::ui;
use crate::lockfile::Lockfile;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const FILE_EXTENSION: &str = "graft";
const VERSION_PREFIX: &str = "V";

const SANDBOX_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/host/bin";

#[derive(Default)]
struct BuildStats {
    built: usize,
    rebuilt: usize,
    installed: usize,
    skipped: usize,
}

pub fn handle_build_and_install_all_targets(
    config: &RuntimeConfig,
    install_deps: bool,
    install_pkgs: bool,
    lock: &mut Lockfile
) -> Result<(), String> {
    let targets: &Vec<String> = match &config.command {
        Command::Build { targets } => Some(targets),
        Command::Install { targets } => Some(targets),
        _ => None,
    }
    .ok_or_else(|| {
        "`handle_build_all_targets` couldn't process command in RuntimeConfig".to_string()
    })?;

    let mut version_provider = crate::pkg_fetch::NetworkVersionProvider::default();
    let mut db = crate::db::Database::open(config.root.as_path(), config.db_directory.as_path());
    let overall_start = Instant::now();
    let mut stats = BuildStats::default();

    for target in targets {
        let installed = db.get(target).ok();
        let locked_version = lock.package(target).map(|p| p.version.clone());

        let skip_before_resolution = !config.force
            && !config.update
            && locked_version.is_none()
            && installed.is_some();

        if skip_before_resolution {
            ui::step(format!(
                "Skipping {target} (already installed; use --force to rebuild)"
            ));
            stats.skipped += 1;
            continue;
        }

        let target_graft_file: GraftFile = get_graft_file_from_name(config, target)?;

        let semantic_version = resolve_package_version(
            target,
            &target_graft_file,
            lock,
            config.update,
            &mut version_provider,
        )?;
        lock.set_version(target, semantic_version.clone());

        if !config.force
            && installed.as_ref().map(|p| &p.version) == Some(&semantic_version)
        {
            ui::step(format!(
                "Skipping {target} {semantic_version} (already installed)"
            ));
            stats.skipped += 1;
            continue;
        }

        let (deps_to_build, post_build_rebuilds) = if config.no_deps {
            (Vec::new(), Vec::new())
        } else {
            ui::step(format!("Resolving dependencies for {target}"));
            let resolved = crate::deps::resolve(
                config,
                &target_graft_file,
                &db,
                lock,
                config.update,
                &mut version_provider,
            )?;
                ui::substep(format!(
                    "{} dependencies across {} stages",
                    resolved.0.iter().flatten().collect::<Vec<&Dependency>>().len(), resolved.0.len()
                ));

            resolved
        };

        if deps_to_build.len() > 0 {
            if !install_deps {
                return Err(format!(
                    "Package {} requires dependencies that aren't installed, and --no-deps is not enabled.",
                    target
                ));
            }
        }

        build_and_install_dependencies(
            config,
            &mut db,
            lock,
            &mut version_provider,
            &deps_to_build,
            "Building",
            &mut stats,
        )?;

        // semantic_version already resolved above; remove the old call here.
        ui::step(format!("Building {target} {semantic_version}"));
        let (src_dir, output_dir) = construct_temp_env(config, &target)?;

        let _sources = fetch_sources(
            &target_graft_file,
            &semantic_version,
            config.root.as_path(),
            src_dir.as_path(),
            &FetchOptions::default(),
            lock,
            config.update,
            config.force,
        )?;

        let v_env = version_env(&semantic_version, VERSION_PREFIX);

        let installed_target = installed_package_from_graft(
            &target_graft_file,
            semantic_version.clone(),
            InstallReason::Explicit,
        );
        let build_start = Instant::now();
        build_graft_pkg(
            target_graft_file,
            &mut db,
            src_dir,
            output_dir.clone(),
            config,
            &v_env,
        )?;
        ui::success(format!(
            "Built {target} {semantic_version} in {}",
            ui::fmt_duration(build_start.elapsed())
        ));
        stats.built += 1;

        if install_pkgs {
            ui::step(format!("Installing {target} {semantic_version}"));
            let install_start = Instant::now();
            let file_count = crate::install::install_package(
                &config.root,
                &output_dir,
                &installed_target,
                &mut db,
                config.force,
            )
            .map_err(|e| {
                format!(
                    "Failed to install '{}' from '{}': {}",
                    target,
                    output_dir.display(),
                    e
                )
            })?;
            ui::success(format!(
                "Installed {target} ({file_count} files) in {}",
                ui::fmt_duration(install_start.elapsed())
            ));
            stats.installed += 1;
            build_and_install_dependencies(
                config,
                &mut db,
                lock,
                &mut version_provider,
                &post_build_rebuilds,
                "Rebuilding",
                &mut stats,
            )?;
        } else if post_build_rebuilds.len() > 0 {
            ui::warn(format!(
                "Couldn't rebuild dependencies - package {target} wasn't installed"
            ));
        }
    }

    ui::step(format!(
        "Finished: {} built, {} rebuilt, {} target(s) installed, {} skipped in {}",
        stats.built,
        stats.rebuilt,
        stats.installed,
        stats.skipped,
        ui::fmt_duration(overall_start.elapsed())
    ));

    Ok(())
}

fn build_and_install_dependencies(
    config: &RuntimeConfig,
    db: &mut Database,
    lock: &mut Lockfile,
    version_provider: &mut dyn VersionProvider,
    build_layers: &crate::deps::BuildLayers,
    action: &str,
    stats: &mut BuildStats,
) -> Result<(), String> {
    let stage_count = build_layers.len();

    for (i, build_stage) in build_layers.iter().enumerate() {
        ui::step(format!(
            "{action} dependencies (stage {}/{}, {} packages)",
            i + 1,
            stage_count,
            build_stage.len()
        ));

        for dep in build_stage {
            let dep_label = match &dep.version {
                PackageVersion::Exact(version) => format!("{} {}", dep.name, version),
                _ => dep.name.clone(),
            };

            ui::step(format!("{action} {dep_label}"));
            let dependency_start = Instant::now();

            let dep_graft_file = get_graft_file_from_name(config, &dep.name)?;
            let (dep_prereqs, dep_post_comp_rebuilds) =
                crate::deps::resolve(config, &dep_graft_file, db, lock, config.update, version_provider)?;
            if dep_prereqs.len() != 0 {
                return Err(format!(
                    "Dependency {} has prerequisites that weren't built:\n{:?}",
                    dep.name, dep_prereqs
                ));
            }

            let (src_dir, output_dir) = construct_temp_env(config, &dep.name)?;

            let package_version = match dep.version {
                PackageVersion::Exact(ref semantic_version) => {
                    fetch_sources(
                        &dep_graft_file,
                        semantic_version,
                        config.root.as_path(),
                        src_dir.as_path(),
                        &FetchOptions::default(),
                        lock,
                        config.update,
                        config.force,
                    )?;
                    semantic_version.clone()
                }
                _ => {
                    return Err(format!(
                        "Couldn't fetch source for {:?}, version found to be non-exact.",
                        dep
                    ));
                }
            };

            let v_env = version_env(&package_version, VERSION_PREFIX);

            let installed = installed_package_from_graft(
                &dep_graft_file,
                package_version.clone(),
                InstallReason::Dependency,
            );

            build_graft_pkg(
                dep_graft_file,
                db,
                src_dir,
                output_dir.clone(),
                config,
                &v_env,
            )?;
            ui::detail(format!("Installing dependency {}", dep.name));
            let file_count = crate::install::install_package(
                &config.root,
                &output_dir,
                &installed,
                db,
                config.force,
            )
            .map_err(|e| {
                format!(
                    "Failed to install dependency '{}' from '{}' while {}: {}",
                    dep.name,
                    output_dir.display(),
                    action.to_lowercase(),
                    e
                )
            })?;

            let completed = if action == "Rebuilding" {
                "Rebuilt"
            } else {
                "Built"
            };
            ui::success(format!(
                "{completed} {dep_label} ({file_count} files, {})",
                ui::fmt_duration(dependency_start.elapsed())
            ));

            if action == "Rebuilding" {
                stats.rebuilt += 1;
            } else {
                stats.built += 1;
            }
        }
    }
    Ok(())
}

pub fn get_graft_file_path_from_name(
    config: &RuntimeConfig,
    pkg: &String,
) -> Result<PathBuf, String> {
    let grafts_path = config.root.join(config.graft_directory.clone());
    let target = format!("{}.{}", pkg, FILE_EXTENSION);
    resolve_graft_path(grafts_path.as_path(), pkg)
        .map_err(|_| format!("Couldn't find graft file for pkg '{}'", pkg))
}

pub fn get_graft_file_from_name(config: &RuntimeConfig, pkg: &String) -> Result<GraftFile, String> {
    let build_file_path: PathBuf = get_graft_file_path_from_name(config, pkg)?;
    let graft_file_text = std::fs::read_to_string(build_file_path)
        .map_err(|_| format!("Couldn't read graft file for pkg '{}'", pkg))?;

    Ok(crate::graft::parse_graft(&graft_file_text).map_err(|e| {
        format!(
            "Failed to parse graft file for pkg '{}' with error:\n{}",
            pkg, e
        )
    })?)
}

pub fn resolve_graft_path(grafts_path: &Path, pkg: &String) -> io::Result<PathBuf> {
    let target_name = format!("{}.{}", pkg, FILE_EXTENSION);
    let mut matches = Vec::new();

    collect_matching_files(grafts_path, OsStr::new(&target_name), &mut matches)?;

    match matches.len() {
        0 => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "Package '{}' not found in {}",
                target_name,
                grafts_path.display()
            ),
        )),
        1 => Ok(matches.pop().unwrap()),
        _ => prompt_selection(matches),
    }
}

fn collect_matching_files(
    dir: &Path,
    target_name: &OsStr,
    results: &mut Vec<PathBuf>,
) -> io::Result<()> {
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

        println!(
            "Invalid selection. Enter a number between 1 and {}.",
            options.len()
        );
    }
}

fn construct_temp_env(
    config: &RuntimeConfig,
    pkg_name: &String,
) -> Result<(PathBuf, PathBuf), String> {
    let package_dir = config.root.join("tmp").join(pkg_name);

    let src_dir = package_dir.join("src");
    let dest_dir = package_dir.join("dest");

    fs::create_dir_all(&src_dir).map_err(|e| format!("Failed to create src directory: {e}"))?;

    fs::create_dir_all(&dest_dir).map_err(|e| format!("Failed to create dest directory: {e}"))?;

    Ok((src_dir, dest_dir))
}

fn installed_package_from_graft(
    graft: &GraftFile,
    version: SemanticVersion,
    reason: InstallReason,
) -> InstalledPackage {
    InstalledPackage {
        name: graft.metadata.name.clone(),
        version,
        description: graft.metadata.description.clone(),
        website: graft.metadata.website.clone(),
        license: graft.metadata.license.clone(),
        reason,
        deps: graft.deps.clone(),
        installed_at: crate::db::now_unix(),
    }
}

pub fn build_graft_pkg(
    pkgfile: GraftFile,
    _db: &mut Database,
    src_dir: PathBuf,
    output_dir: PathBuf,
    config: &RuntimeConfig,
    version_vars: &[(String, String)],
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

    ui::flush();

    if bubblewrap_available() {
        run_with_bubblewrap(
            pkg_name,
            &package_dir,
            &script,
            version_vars,
            &config.env_passthrough,
            config.verbose,
            config.quiet,
        )?;
    } else if config.force {
        ui::warn(format!(
            "bubblewrap ('bwrap') was not found; running build commands for '{}' without a sandbox because --force is set. Absolute paths such as /dest target the host filesystem.",
            pkg_name
        ));
        run_without_bubblewrap(
            pkg_name,
            &src_dir,
            &output_dir,
            &script,
            version_vars,
            &config.env_passthrough,
            config.verbose,
            config.quiet,
        )?;
    } else {
        return Err(format!(
            "bubblewrap ('bwrap') was not found; refusing to run unsandboxed build commands for '{}'. Re-run with --force to override.",
            pkg_name
        ));
    }

    Ok(())
}

fn command_script(pkgfile: &GraftFile, verbose: bool) -> String {
    let mut script = String::from("set -e\n");

    if verbose {
        script.push_str("set -x\n");
    }

    for commands in [
        &pkgfile.prep_cmds,
        &pkgfile.build_cmds,
        &pkgfile.install_cmds,
    ] {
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

fn sandbox_env(
    version_vars: &[(String, String)],
    passthrough: &[String],
    graft_dest: &Path,
    host_env: impl Fn(&str) -> Option<OsString>,
) -> Vec<(OsString, OsString)> {
    let mut env = Vec::new();

    for name in passthrough {
        if is_reserved_build_env(name) {
            continue;
        }
        if let Some(value) = host_env(name) {
            env.push((OsString::from(name.as_str()), value));
        }
    }

    env.push((
        OsString::from("GRAFT_DEST"),
        graft_dest.as_os_str().to_os_string(),
    ));
    env.push((OsString::from("HOME"), OsString::from("/tmp")));
    env.push((OsString::from("TMPDIR"), OsString::from("/tmp")));
    env.push((OsString::from("TAR_OPTIONS"), OsString::from("--no-same-owner")));
    env.push((OsString::from("PATH"), OsString::from(SANDBOX_PATH)));

    for (key, value) in version_vars {
        env.push((OsString::from(key.as_str()), OsString::from(value.as_str())));
    }

    env
}

fn is_reserved_build_env(name: &str) -> bool {
    matches!(
        name,
        "GRAFT_DEST" | "HOME" | "TMPDIR" | "TAR_OPTIONS" | "PATH"
    ) || name
        .strip_prefix('V')
        .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
}

fn run_with_bubblewrap(
    pkg_name: &str,
    package_dir: &Path,
    script: &str,
    version_vars: &[(String, String)],
    env_passthrough: &[String],
    verbose: bool,
    quiet: bool,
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
        "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/host", "/nix", "/opt", "/tools",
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
        .arg("--clearenv");

    for (key, value) in sandbox_env(
        version_vars,
        env_passthrough,
        Path::new("/dest"),
        |name| std::env::var_os(name),
    ) {
        command.arg("--setenv").arg(key).arg(value);
    }

    command
        .arg("--chdir")
        .arg("/src")
        .arg("/bin/sh")
        .arg("-c")
        .arg(script)
        .stdout(if verbose {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .stderr(if verbose || !quiet {
            Stdio::inherit()
        } else {
            Stdio::null()
        });

    let status = run_process_with_spinner(
        &mut command,
        &format!("Running build script for {pkg_name}"),
    )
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
    version_vars: &[(String, String)],
    env_passthrough: &[String],
    verbose: bool,
    quiet: bool,
) -> Result<(), String> {
    let mut command = ProcessCommand::new("/bin/sh");
    command
        .arg("-c")
        .arg(script)
        .current_dir(src_dir)
        .env_clear();

    for (key, value) in sandbox_env(
        version_vars,
        env_passthrough,
        output_dir,
        |name| std::env::var_os(name),
    ) {
        command.env(key, value);
    }
    command.stdout(if verbose {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .stderr(if verbose || !quiet {
            Stdio::inherit()
        } else {
            Stdio::null()
        });

    let status = run_process_with_spinner(
        &mut command,
        &format!("Running build script for {pkg_name}"),
    )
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

fn run_process_with_spinner(command: &mut ProcessCommand, label: &str) -> io::Result<ExitStatus> {
    ui::with_spinner(label, || {
        let mut child = command.spawn()?;

        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status),
                Ok(None) => thread::sleep(Duration::from_millis(100)),
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error);
                }
            }
        }
    })
}

fn add_ro_bind_if_exists(command: &mut ProcessCommand, dest: &str) {
    let path = Path::new(dest);

    if path.exists() {
        let source = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        command.arg("--ro-bind").arg(source).arg(dest);
    }
}

fn version_env(version: &SemanticVersion, prefix: &str) -> Vec<(String, String)> {
    let mut vars = Vec::with_capacity(version.components.len() + 1);

    vars.push((prefix.to_string(), version.to_string()));

    for (index, component) in version.components.iter().enumerate() {
        vars.push((format!("{}{}", prefix, index + 1), component.to_string()));
    }

    vars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graft::PackageMetadata;
    use std::collections::HashMap;

    fn test_graft(name: &str) -> GraftFile {
        GraftFile {
            metadata: PackageMetadata {
                name: name.to_string(),
                description: None,
                website: None,
                license: None,
                version: PackageVersion::Any,
            },
            deps: Vec::new(),
            make_deps: Vec::new(),
            bootstrap_deps: HashMap::new(),
            sources: Vec::new(),
            prep_cmds: vec!["echo prepare".to_string()],
            build_cmds: vec!["make".to_string()],
            install_cmds: vec!["make install".to_string()],
        }
    }

    #[test]
    fn script_runs_all_commands_in_one_shell() {
        let script = command_script(&test_graft("foo"), false);

        assert!(script.starts_with("set -e\n"));
        assert!(!script.contains("set -x"));
        assert!(script.contains("echo prepare"));
        assert!(script.contains("make\n"));
        assert!(script.contains("make install"));
    }

    #[test]
    fn verbose_script_enables_tracing() {
        let script = command_script(&test_graft("foo"), true);

        assert!(script.contains("set -x\n"));
        assert!(script.contains("echo prepare"));
    }

    fn contains(env: &[(OsString, OsString)], key: &str, value: &str) -> bool {
        env.iter().any(|(k, v)| {
            k.as_os_str() == OsStr::new(key) && v.as_os_str() == OsStr::new(value)
        })
    }

    #[test]
    fn sandbox_env_only_passes_allowlisted_host_variables() {
        let env = sandbox_env(
            &[("V".to_string(), "1.2.3".to_string())],
            &["CC".to_string()],
            Path::new("/dest"),
            |name| match name {
                "CC" => Some(OsString::from("clang")),
                "AWS_SECRET_ACCESS_KEY" => Some(OsString::from("secret")),
                _ => None,
            },
        );

        assert!(contains(&env, "CC", "clang"));
        assert!(contains(&env, "GRAFT_DEST", "/dest"));
        assert!(contains(&env, "V", "1.2.3"));
        assert!(!env
            .iter()
            .any(|(key, _)| key.as_os_str() == OsStr::new("AWS_SECRET_ACCESS_KEY")));
    }

    #[test]
    fn sandbox_env_cannot_override_hardened_variables() {
        let env = sandbox_env(
            &[],
            &["PATH".to_string(), "HOME".to_string(), "V".to_string()],
            Path::new("/dest"),
            |_| Some(OsString::from("/host/bin")),
        );

        assert_eq!(
            env.iter()
                .filter(|(key, _)| key.as_os_str() == OsStr::new("PATH"))
                .count(),
            1
        );
        assert!(contains(&env, "PATH", SANDBOX_PATH));
        assert!(contains(&env, "HOME", "/tmp"));
    }
}
