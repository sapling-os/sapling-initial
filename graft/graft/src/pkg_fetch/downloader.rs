use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use std::os::unix::fs::PermissionsExt;

use crate::graft::*;
use crate::pkg_fetch::VersionProvider;
use crate::ui;
use crate::lockfile::{LockedHash, LockedKind, LockedSource, Lockfile};


#[derive(Debug, Clone)]
pub struct FetchOptions {
    pub timeout_secs: u64,
    pub verify_hashes: bool,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            timeout_secs: 60,
            verify_hashes: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchedKind {
    File,
    Directory,
}

#[derive(Debug, Clone)]
pub struct FetchedSource {
    pub index: usize,
    pub path: PathBuf,
    pub kind: FetchedKind,
    pub computed_hash: Option<String>,
}

enum GitCheckout {
    BranchOrTag(String),
    Commit(String),
}

#[derive(Debug, Clone)]
enum ExpectedHash {
    Verify(LockedHash),
    TrustFirstUse(HashAlgorithm),
    VerifyTarballSig {
        algorithm: HashAlgorithm,
        sig_urls: Vec<String>,
        gpg: String,
        allow_trust_first_use: bool,
    }
}

pub fn fetch_sources(
    pkg: &GraftFile,
    version: &SemanticVersion,
    root_dir: &Path,
    destination: &Path,
    options: &FetchOptions,
    lock: &mut Lockfile,
    update: bool,
    force: bool,
) -> Result<Vec<FetchedSource>, String> {
    fs::create_dir_all(destination).map_err(|error| {
        format!(
            "failed to create source directory '{}': {}",
            destination.display(),
            error
        )
    })?;

    let mut fetched = Vec::with_capacity(pkg.sources.len());

    if !pkg.sources.is_empty() {
        ui::detail(format!(
            "Fetching {} source{} for {}",
            pkg.sources.len(),
            if pkg.sources.len() == 1 { "" } else { "s" },
            pkg.metadata.name
        ));
    }

    for (index, source) in pkg.sources.iter().enumerate() {
        fetched.push(fetch_source(
            index,
            source,
            version,
            root_dir,
            destination,
            options,
            &pkg.metadata.name,
            lock,
            update,
            force,
        )?);
    }

    Ok(fetched)
}

fn exact_version(version: &PackageVersion) -> Option<SemanticVersion> {
    match version {
        PackageVersion::Exact(version) => Some(version.clone()),
        PackageVersion::Auto(inner) => exact_version(inner),
        _ => None,
    }
}

fn fetch_source(
    index: usize,
    source: &Source,
    version: &SemanticVersion,
    root_dir: &Path,
    destination: &Path,
    options: &FetchOptions,
    package: &str,
    lock: &mut Lockfile,
    update: bool,
    force: bool,
) -> Result<FetchedSource, String> {
    let locked = lock.source(package, version, index).cloned();

    match source.source_url.scheme {
        SourceScheme::Http | SourceScheme::File => {
            let (url, raw_filename) = prepare_http_source(source, version, options)?;
            let filename = sanitize_filename(&raw_filename)?;

            let expected = resolve_expected_hash(
                source, &url, &filename, version, locked.as_ref(), update, force, options,
            )?;

            let (path, hash) = fetch_http_file(
                index,
                &url,
                &filename,
                destination,
                options,
                expected.as_ref(),
            )?;

            let kind = match source.source_url.scheme {
                SourceScheme::Http => LockedKind::Http,
                _ => LockedKind::File,
            };

            lock.set_source(
                package,
                index,
                LockedSource {
                    kind,
                    url,
                    hash,
                    commit: None,
                },
            )?;

            Ok(FetchedSource {
                index,
                path,
                kind: FetchedKind::File,
                computed_hash: None,
            })
        }
        SourceScheme::Git => {
            let url = expand_template(&source.source_url.url, version)?;
            let locked_commit = if update {
                None
            } else {
                locked.as_ref().and_then(|l| l.commit.clone())
            };

            let checkout = match locked_commit.as_deref() {
                Some(commit) => Some(GitCheckout::Commit(commit.to_string())),
                None => checkout_from_git_ref(source.source_url.git_ref.as_ref(), version)?,
            };

            let repo_name = repo_name(&url);
            let dir_name = sanitize_filename(&format!("{}-{}", repo_name, version))?;
            let path = clone_git(index, &url, checkout.as_ref(), &dir_name, destination)?;

            let head = git_head(&path)?;
            if let Some(expected) = locked_commit {
                if !head.eq_ignore_ascii_case(&expected) {
                    return Err(format!(
                        "git source '{}' resolved to commit {}, but the lockfile pins {}",
                        url, head, expected
                    ));
                }
            }

            lock.set_source(
                package,
                index,
                LockedSource {
                    kind: LockedKind::Git,
                    url,
                    hash: None,
                    commit: Some(head),
                },
            )?;

            Ok(FetchedSource {
                index,
                path,
                kind: FetchedKind::Directory,
                computed_hash: None,
            })
        }
        SourceScheme::Local => {
            let source_path = local_source_path(&source.source_url.url, root_dir)?;
            let filename = source_path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| {
                    format!(
                        "could not determine filename for local source '{}'",
                        source_path.display()
                    )
                })?;
            let filename = sanitize_filename(filename)?;

            let expected = match &source.hash {
                Some(Checksum::Explicit { algorithm, value }) => {
                    Some(ExpectedHash::Verify(LockedHash {
                        algorithm: *algorithm,
                        value: value.to_ascii_lowercase(),
                    }))
                }
                Some(Checksum::Auto { algorithm }) => {
                    let algorithm = (*algorithm).unwrap_or_default();
                    match locked.as_ref().and_then(|l| l.hash.clone()) {
                        Some(hash) if !update => Some(ExpectedHash::Verify(hash)),
                        _ => Some(ExpectedHash::TrustFirstUse(algorithm)),
                    }
                }
                None => locked
                    .as_ref()
                    .and_then(|l| l.hash.clone())
                    .map(ExpectedHash::Verify),
            };

            let (path, hash) = copy_local_file(
                index,
                &source_path,
                &filename,
                destination,
                options,
                expected.as_ref(),
            )?;

            lock.set_source(
                package,
                index,
                LockedSource {
                    kind: LockedKind::Local,
                    url: source.source_url.url.clone(),
                    hash,
                    commit: None,
                },
            )?;

            Ok(FetchedSource {
                index,
                path,
                kind: FetchedKind::File,
                computed_hash: None,
            })
        }
    }
}

fn prepare_http_source(
    source: &Source,
    version: &SemanticVersion,
    options: &FetchOptions,
) -> Result<(String, String), String> {
    let url: String = expand_template(&source.source_url.url, version)?;

    if let Some(template) = &source.source_match {
        let pattern = expand_template(template, version)?;
        let base = if url.ends_with('/') {
            url
        } else {
            String::from(format!("{}/", url)) // genuinely don't know why ts String::from is
            // neccesary but the compiler was compaining
        };

        if pattern.contains('*') || pattern.contains('?') {
            let body = fetch_http_text(&base, options)?;
            let mut matches: Vec<String> = listing_candidates(&body)
                .into_iter()
                .filter(|candidate| wildcard_match(&pattern, candidate))
                .collect();

            matches.sort();
            matches.dedup();

            match matches.as_slice() {
                [filename] => Ok((join_url(&base, filename), filename.clone())),
                [] => Err(format!(
                    "no source file matching '{}' in '{}'",
                    pattern, base
                )),
                _ => Err(format!(
                    "multiple source files match '{}' in '{}': {:?}",
                    pattern, base, matches
                )),
            }
        } else {
            Ok((join_url(&base, &pattern), pattern))
        }
    } else {
        if url.ends_with('/') {
            return Err(format!(
                "source_url '{}' is a directory but source_match is missing",
                url
            ));
        }

        let filename = filename_from_url(&url)
            .ok_or_else(|| format!("could not determine filename from '{}'", url))?;

        Ok((url, filename))
    }
}

fn fetch_http_file(
    index: usize,
    url: &str,
    filename: &str,
    destination: &Path,
    options: &FetchOptions,
    expected: Option<&ExpectedHash>,
) -> Result<(PathBuf, Option<LockedHash>), String> {
    let final_path = destination.join(filename);

    if final_path.is_file() {
        if let Some(expected) = expected {
            if let Ok(hash) = finalize_expected_hash(final_path.as_path(), expected, destination, index, options) {
                ui::substep(format!("Using cached {filename}"));
                return Ok((final_path, Some(hash)));
            }
        }
    }

    let temp_path = temp_path(destination, "download", index);
    let _ = fs::remove_file(&temp_path);

    let total = if ui::live_progress_enabled() {
        remote_content_length(url, options)
    } else {
        None
    };
    let mut progress = ui::Progress::new(format!("Downloading {filename}"), total);

    if let Err(error) = download_url_to_file(url, temp_path.as_path(), options, &mut progress) {
        progress.abort();
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }

    let bytes = fs::metadata(&temp_path)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    progress.finish(bytes);

    let hash = match expected {
        Some(expected) => match finalize_expected_hash(temp_path.as_path(), expected, destination, index, options) {
            Ok(hash) => Some(hash),
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        },
        None => None,
    };

    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|error| {
            format!(
                "failed to replace existing source '{}': {}",
                final_path.display(),
                error
            )
        })?;
    }

    fs::rename(&temp_path, &final_path).map_err(|error| {
        let _ = fs::remove_file(&temp_path);
        format!(
            "failed to move downloaded source into '{}': {}",
            final_path.display(),
            error
        )
    })?;

    Ok((final_path, hash))
}

fn copy_local_file(
    index: usize,
    source_path: &Path,
    filename: &str,
    destination: &Path,
    options: &FetchOptions,
    expected: Option<&ExpectedHash>,
) -> Result<(PathBuf, Option<LockedHash>), String> {
    if !source_path.is_file() {
        return Err(format!(
            "local source '{}' is not a regular file",
            source_path.display()
        ));
    }

    let final_path = destination.join(filename);

    if final_path.is_file() {
        if let Some(expected) = expected {
            if let Ok(hash) = verify_expected_hash(final_path.as_path(), expected, options) {
                ui::substep(format!("Using cached {filename}"));
                return Ok((final_path, Some(hash)));
            }
        }
    }

    let started = Instant::now();
    ui::substep(format!("Copying {filename}"));

    let temp_path = temp_path(destination, "local", index);
    let _ = fs::remove_file(&temp_path);

    fs::copy(source_path, &temp_path).map_err(|error| {
        format!(
            "failed to copy local source '{}' to '{}': {}",
            source_path.display(),
            temp_path.display(),
            error
        )
    })?;

    let hash = match expected {
        Some(expected) => match verify_expected_hash(temp_path.as_path(), expected, options) {
            Ok(hash) => Some(hash),
            Err(error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(error);
            }
        },
        None => None,
    };

    if final_path.exists() {
        fs::remove_file(&final_path).map_err(|error| {
            format!(
                "failed to replace existing source '{}': {}",
                final_path.display(),
                error
            )
        })?;
    }

    fs::rename(&temp_path, &final_path).map_err(|error| {
        let _ = fs::remove_file(&temp_path);
        format!(
            "failed to move local source into '{}': {}",
            final_path.display(),
            error
        )
    })?;

    ui::success(format!(
        "Copied {filename} in {}",
        ui::fmt_duration(started.elapsed())
    ));

    Ok((final_path, hash))
}

fn checkout_from_git_ref(
    git_ref: Option<&GitRef>,
    version: &SemanticVersion,
) -> Result<Option<GitCheckout>, String> {
    match git_ref {
        None => Ok(None),
        Some(GitRef::Tag(tag)) => Ok(Some(GitCheckout::BranchOrTag(expand_template(
            tag, version,
        )?))),
        Some(GitRef::Branch(branch)) => Ok(Some(GitCheckout::BranchOrTag(expand_template(
            branch, version,
        )?))),
        Some(GitRef::Commit(commit)) => {
            Ok(Some(GitCheckout::Commit(expand_template(commit, version)?)))
        }
    }
}

fn clone_git(
    index: usize,
    url: &str,
    checkout: Option<&GitCheckout>,
    dir_name: &str,
    destination: &Path,
) -> Result<PathBuf, String> {
    let final_path = destination.join(dir_name);

    if final_path.exists() {
        if let Some(GitCheckout::Commit(commit)) = checkout {
            let head = git_head(final_path.as_path())?;
            if !head.eq_ignore_ascii_case(commit) {
                fs::remove_dir_all(&final_path).map_err(|e| {
                    format!(
                        "failed to discard stale git checkout '{}': {}",
                        final_path.display(),
                        e
                    )
                })?;
            } else {
                ui::substep(format!("Using cached {dir_name}"));
                return Ok(final_path);
            }
        } else {
            ui::substep(format!("Using cached {dir_name}"));
            return Ok(final_path);
        }
    }

    let started = Instant::now();
    ui::substep(format!("Cloning {url}"));

    let temp_path = temp_path(destination, "git", index);

    if temp_path.exists() {
        fs::remove_dir_all(&temp_path).map_err(|error| {
            format!(
                "failed to remove stale git temporary directory '{}': {}",
                temp_path.display(),
                error
            )
        })?;
    }

    let result = (|| -> Result<(), String> {
        match checkout {
            Some(GitCheckout::BranchOrTag(reference)) => {
                run_git(&[
                    OsString::from("clone"),
                    OsString::from("--depth"),
                    OsString::from("1"),
                    OsString::from("--branch"),
                    OsString::from(reference.as_str()),
                    OsString::from("--"),
                    OsString::from(url),
                    temp_path.as_os_str().to_os_string(),
                ])?;
            }
            Some(GitCheckout::Commit(commit)) => {
                run_git(&[OsString::from("init"), temp_path.as_os_str().to_os_string()])?;

                run_git(&[
                    OsString::from("-C"),
                    temp_path.as_os_str().to_os_string(),
                    OsString::from("remote"),
                    OsString::from("add"),
                    OsString::from("origin"),
                    OsString::from(url),
                ])?;

                run_git(&[
                    OsString::from("-C"),
                    temp_path.as_os_str().to_os_string(),
                    OsString::from("fetch"),
                    OsString::from("--depth"),
                    OsString::from("1"),
                    OsString::from("origin"),
                    OsString::from(commit.as_str()),
                ])?;

                run_git(&[
                    OsString::from("-C"),
                    temp_path.as_os_str().to_os_string(),
                    OsString::from("checkout"),
                    OsString::from("--detach"),
                    OsString::from("FETCH_HEAD"),
                ])?;
            }
            None => {
                run_git(&[
                    OsString::from("clone"),
                    OsString::from("--depth"),
                    OsString::from("1"),
                    OsString::from("--"),
                    OsString::from(url),
                    temp_path.as_os_str().to_os_string(),
                ])?;
            }
        }

        Ok(())
    })();

    if let Err(error) = result {
        let _ = fs::remove_dir_all(&temp_path);
        return Err(error);
    }

    fs::rename(&temp_path, &final_path).map_err(|error| {
        let _ = fs::remove_dir_all(&temp_path);
        format!(
            "failed to move git source into '{}': {}",
            final_path.display(),
            error
        )
    })?;

    ui::success(format!(
        "Cloned {dir_name} in {}",
        ui::fmt_duration(started.elapsed())
    ));

    Ok(final_path)
}

fn git_head(path: &Path) -> Result<String, String> {
    let output = run_git(&[
        OsString::from("-C"),
        path.as_os_str().to_os_string(),
        OsString::from("rev-parse"),
        OsString::from("HEAD"),
    ])?;
    Ok(output.trim().to_string())
}


fn local_source_path(raw: &str, root_dir: &Path) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err("local source path cannot be empty".to_string());
    }

    let path = Path::new(raw);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root_dir.join(path)
    };

    if !resolved.exists() {
        return Err(format!(
            "local source '{}' does not exist",
            resolved.display()
        ));
    }

    Ok(resolved)
}

fn repo_name(url: &str) -> String {
    let trimmed = url.trim_end_matches('/');
    let name = trimmed.rsplit('/').next().unwrap_or("source");
    let name = name.strip_suffix(".git").unwrap_or(name);

    if name.is_empty() {
        "source".to_string()
    } else {
        name.to_string()
    }
}

fn verify_directory_hash(checksum: Option<&Checksum>) -> Result<Option<String>, String> {
    match checksum {
        None => Ok(None),
        Some(_) => {
            Err("checksum verification is not supported for git directory sources".to_string())
        }
    }
}

fn verify_file_checksum(
    path: &Path,
    checksum: Option<&Checksum>,
    options: &FetchOptions,
) -> Result<Option<String>, String> {
    let Some(checksum) = checksum else {
        return Ok(None);
    };

    if !options.verify_hashes {
        return Ok(None);
    }

    match checksum {
        Checksum::Explicit { algorithm, value } => {
            let actual = compute_hash(path, *algorithm)?;

            if actual.eq_ignore_ascii_case(value) {
                Ok(Some(actual))
            } else {
                Err(format!(
                    "checksum mismatch for '{}': expected {}, got {}",
                    path.display(),
                    value,
                    actual
                ))
            }
        }
        Checksum::Auto { algorithm } => {
            let algorithm = (*algorithm).unwrap_or_default();
            Ok(Some(compute_hash(path, algorithm)?))
        }
    }
}

fn compute_hash(path: &Path, algorithm: HashAlgorithm) -> Result<String, String> {
    let program = match algorithm {
        HashAlgorithm::Sha256 => "sha256sum",
        HashAlgorithm::Sha512 => "sha512sum",
        HashAlgorithm::Blake3 => "b3sum",
    };

    let output = run_command(
        program,
        &[OsString::from("--"), path.as_os_str().to_os_string()],
        &[],
    )?;

    output
        .split_whitespace()
        .next()
        .map(|hash| hash.to_ascii_lowercase())
        .ok_or_else(|| format!("'{}' produced no hash for '{}'", program, path.display()))
}

fn download_url_to_file(
    url: &str,
    path: &Path,
    options: &FetchOptions,
    progress: &mut ui::Progress,
) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("unsupported download URL '{}'", url));
    }

    let mut command = Command::new("curl");
    command
        .arg("-fsSL")
        .arg("--proto")
        .arg("=http,https")
        .arg("--proto-redir")
        .arg("=http,https")
        .arg("--connect-timeout")
        .arg("30")
        .arg("--max-time")
        .arg(options.timeout_secs.to_string())
        .arg("-o")
        .arg(path)
        .arg("--")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|error| format!("failed to run 'curl': {}", error))?;

    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "failed to capture curl stderr".to_string())?;

    let reader = thread::spawn(move || {
        let mut buffer = String::new();
        let _ = stderr.read_to_string(&mut buffer);
        buffer
    });

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let detail = reader.join().unwrap_or_default();

                if status.success() {
                    if let Ok(metadata) = fs::metadata(path) {
                        progress.update(metadata.len());
                    }
                    return Ok(());
                }

                return Err(format!("'curl' exited with {}: {}", status, detail.trim()));
            }
            Ok(None) => {
                if let Ok(metadata) = fs::metadata(path) {
                    progress.update(metadata.len());
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(format!("failed to wait for 'curl': {}", error));
            }
        }
    }
}

fn remote_content_length(url: &str, options: &FetchOptions) -> Option<u64> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return None;
    }

    let max_time = options.timeout_secs.min(30).to_string();
    let output = Command::new("curl")
        .args([
            "-fsSIL",
            "--proto",
            "=http,https",
            "--proto-redir",
            "=http,https",
            "--connect-timeout",
            "30",
            "--max-time",
            max_time.as_str(),
            "--",
            url,
        ])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let headers = String::from_utf8_lossy(&output.stdout);

    headers.lines().rev().find_map(|line| {
        let (name, value) = line.split_once(':')?;

        if name.trim().eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok()
        } else {
            None
        }
    })
}

fn fetch_http_text(url: &str, options: &FetchOptions) -> Result<String, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("unsupported index URL '{}'", url));
    }

    run_command(
        "curl",
        &[
            OsString::from("-fsSL"),
            OsString::from("--proto"),
            OsString::from("=http,https"),
            OsString::from("--proto-redir"),
            OsString::from("=http,https"),
            OsString::from("--connect-timeout"),
            OsString::from("30"),
            OsString::from("--max-time"),
            OsString::from(options.timeout_secs.to_string()),
            OsString::from("--"),
            OsString::from(url),
        ],
        &[],
    )
}

fn run_git(args: &[OsString]) -> Result<String, String> {
    run_command("git", args, &[("GIT_TERMINAL_PROMPT", "0")])
}

fn run_command(program: &str, args: &[OsString], envs: &[(&str, &str)]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .envs(envs.iter().copied())
        .output()
        .map_err(|error| format!("failed to run '{}': {}", program, error))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);

        let detail = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };

        return Err(format!(
            "'{}' exited with {}: {}",
            program, output.status, detail
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn temp_path(destination: &Path, kind: &str, index: usize) -> PathBuf {
    destination.join(format!(
        ".graft-{}-{}-{}.part",
        kind,
        std::process::id(),
        index
    ))
}

fn expand_template(template: &str, version: &SemanticVersion) -> Result<String, String> {
    let characters: Vec<char> = template.chars().collect();
    let mut output = String::new();
    let mut index = 0;

    while index < characters.len() {
        if characters[index] == '{' {
            let mut end = index + 1;
            let mut digits = String::new();

            while end < characters.len() && characters[end].is_ascii_digit() {
                digits.push(characters[end]);
                end += 1;
            }

            if end >= characters.len() || characters[end] != '}' || digits.is_empty() {
                return Err(format!("invalid version template '{}'", template));
            }

            let component = digits
                .parse::<usize>()
                .map_err(|_| format!("invalid version template '{}'", template))?;

            let value = version.components.get(component - 1).ok_or_else(|| {
                format!(
                    "version '{}' has no component {} required by template '{}'",
                    version, component, template
                )
            })?;

            output.push_str(&value.to_string());
            index = end + 1;
        } else {
            output.push(characters[index]);
            index += 1;
        }
    }

    Ok(output)
}

fn sanitize_filename(name: &str) -> Result<String, String> {
    let name = name.trim();

    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return Err(format!("unsafe source filename '{}'", name));
    }

    Ok(name.to_string())
}

fn filename_from_url(url: &str) -> Option<String> {
    normalize_candidate(url)
}

fn join_url(base: &str, filename: &str) -> String {
    let encoded = percent_encode_segment(filename);

    if base.ends_with('/') {
        format!("{}{}", base, encoded)
    } else {
        format!("{}/{}", base, encoded)
    }
}

fn percent_encode_segment(value: &str) -> String {
    let mut output = String::new();

    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(byte as char)
            }
            _ => output.push_str(&format!("%{:02X}", byte)),
        }
    }

    output
}

fn listing_candidates(body: &str) -> BTreeSet<String> {
    let mut candidates = BTreeSet::new();
    let lower = body.to_ascii_lowercase();
    let mut offset = 0;

    while let Some(relative) = lower[offset..].find("href") {
        let start = offset + relative + 4;
        let rest = body[start..].trim_start();

        if let Some(rest) = rest.strip_prefix('=') {
            let rest = rest.trim_start();

            if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let value = &rest[quote.len_utf8()..];
                let raw = value.split(quote).next().unwrap_or(value);

                if let Some(candidate) = normalize_candidate(raw) {
                    candidates.insert(candidate);
                }
            } else {
                let raw = rest
                    .split(|c: char| c.is_whitespace() || c == '>')
                    .next()
                    .unwrap_or("");

                if let Some(candidate) = normalize_candidate(raw) {
                    candidates.insert(candidate);
                }
            }
        }

        offset = start;
    }

    for token in body.split_whitespace() {
        let token = token
            .trim_matches(|c: char| matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']'));

        if let Some(candidate) = normalize_candidate(token) {
            candidates.insert(candidate);
        }
    }

    candidates
}

fn normalize_candidate(raw: &str) -> Option<String> {
    let raw = raw.trim();

    if raw.is_empty() || raw.starts_with('#') || raw.starts_with('?') {
        return None;
    }

    let lower = raw.to_ascii_lowercase();

    if lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("data:")
    {
        return None;
    }

    let without_fragment = raw.split('#').next().unwrap_or(raw);
    let without_query = without_fragment
        .split('?')
        .next()
        .unwrap_or(without_fragment);
    let decoded = percent_decode(without_query);
    let trimmed = decoded.trim_end_matches('/');
    let name = trimmed.rsplit('/').next()?;

    if name.is_empty() || name == "." || name == ".." {
        return None;
    }

    Some(name.to_string())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                output.push(high * 16 + low);
                index += 3;
                continue;
            }
        }

        output.push(bytes[index]);
        index += 1;
    }

    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();

    wildcard_match_inner(&pattern, &text, 0, 0)
}

fn wildcard_match_inner(
    pattern: &[char],
    text: &[char],
    pattern_index: usize,
    text_index: usize,
) -> bool {
    if pattern_index == pattern.len() {
        return text_index == text.len();
    }

    match pattern[pattern_index] {
        '*' => {
            for next_index in text_index..=text.len() {
                if wildcard_match_inner(pattern, text, pattern_index + 1, next_index) {
                    return true;
                }
            }

            false
        }
        '?' => {
            text_index < text.len()
                && wildcard_match_inner(pattern, text, pattern_index + 1, text_index + 1)
        }
        literal => {
            text_index < text.len()
                && text[text_index] == literal
                && wildcard_match_inner(pattern, text, pattern_index + 1, text_index + 1)
        }
    }
}

pub fn resolve_package_version(
    package: &str,
    pkg: &GraftFile,
    lock: &Lockfile,
    update: bool,
    versions: &mut dyn VersionProvider,
) -> Result<SemanticVersion, String> {
    let constraint = pkg.metadata.version.clone();

    if !update {
        if let Some(locked) = lock.package(package) {
            if constraint.contains(&locked.version) {
                return Ok(locked.version.clone());
            }
            return Err(format!(
                "locked version {} of '{}' no longer satisfies {:?}; run `graft --update` to re-resolve",
                locked.version, package, constraint
            ));
        }
    }

    resolve_available_version(package, &pkg.sources, &constraint, versions)
}

pub fn resolve_available_version(
    package: &str,
    sources: &[Source],
    constraint: &PackageVersion,
    versions: &mut dyn VersionProvider,
) -> Result<SemanticVersion, String> {
    if let Some(version) = exact_version(constraint) {
        return Ok(version);
    }

    let mut candidates = versions.available_versions(package, sources)?;
    candidates.retain(|candidate| constraint.contains(candidate));
    candidates.sort();
    candidates.dedup();

    candidates
        .pop()
        .ok_or_else(|| format!("no version of '{}' satisfies {:?}", package, constraint))
}

fn resolve_expected_hash(
    source: &Source,
    url: &str,
    filename: &str,
    version: &SemanticVersion,
    locked: Option<&LockedSource>,
    update: bool,
    force: bool,
    options: &FetchOptions,
) -> Result<Option<ExpectedHash>, String> {
    let checksum = match &source.hash {
        None => {
            return Ok(locked
                .and_then(|l| l.hash.clone())
                .map(ExpectedHash::Verify));
        }
        Some(checksum) => checksum,
    };

    match checksum {
        Checksum::Explicit { algorithm, value } => Ok(Some(ExpectedHash::Verify(LockedHash {
            algorithm: *algorithm,
            value: value.to_ascii_lowercase(),
        }))),
        Checksum::Auto { algorithm } => {
            let algorithm = (*algorithm).unwrap_or_default();

            if !update {
                if let Some(hash) = locked.and_then(|l| l.hash.clone()) {
                    return Ok(Some(ExpectedHash::Verify(hash)));
                }
            }

            match discover_upstream_hash(source, url, filename, version, algorithm, options)? {
                Some(hash) => Ok(Some(ExpectedHash::Verify(hash))),
                None => {
                    if let Some(gpg) = &source.gpg {
                        Ok(Some(ExpectedHash::VerifyTarballSig {
                            algorithm,
                            sig_urls: vec![format!("{}.sig", url), format!("{}.asc", url)],
                            gpg: gpg.clone(),
                            allow_trust_first_use: force,
                        }))
                    } else if force {
                        ui::warn(format!(
                            "no upstream hash found for {filename}; pinning the local hash because --force is set (trust-on-first-use)"
                        ));
                        Ok(Some(ExpectedHash::TrustFirstUse(algorithm)))
                    } else {
                        Err(format!(
                            "no upstream hash found for '{filename}'; add `hash_url` to the @source block or pass --force to trust the first download"
                        ))
                    }
                }
            }
        }
    }
}

fn discover_upstream_hash(
    source: &Source,
    url: &str,
    filename: &str,
    version: &SemanticVersion,
    algorithm: HashAlgorithm,
    options: &FetchOptions,
) -> Result<Option<LockedHash>, String> {
    for candidate in hash_candidates(source, url, version, algorithm) {
        let body = match fetch_http_text(&candidate, options) {
            Ok(body) => body,
            Err(_) => continue,
        };

        let body = if let Some(gpg) = &source.gpg {
            match verify_signed_manifest(&candidate, &body, gpg, options) {
                Ok(verified) => verified,
                Err(error) => {
                    ui::warn(format!(
                        "ignoring checksum manifest '{}': {}",
                        candidate, error
                    ));
                    continue;
                }
            }
        } else {
            body
        };

        let match_name = match &source.hash_match {
            Some(template) => expand_template(template, version)?,
            None => filename.to_string(),
        };
        if let Some(value) = extract_hash(&body, algorithm, &match_name) {
            return Ok(Some(LockedHash { algorithm, value }));
        }
    }

    Ok(None)
}

fn hash_candidates(
    source: &Source,
    url: &str,
    version: &SemanticVersion,
    algorithm: HashAlgorithm,
) -> Vec<String> {
    if let Some(template) = &source.hash_url {
        if let Ok(expanded) = expand_template(template, version) {
            return vec![expanded];
        }
    }

    let (suffix, manifests): (&str, &[&str]) = match algorithm {
        HashAlgorithm::Sha256 => (
            "sha256",
            &["SHA256SUMS", "SHA256SUMS.txt", "sha256sums.txt", "checksums.txt"],
        ),
        HashAlgorithm::Sha512 => (
            "sha512",
            &["SHA512SUMS", "SHA512SUMS.txt", "sha512sums.txt"],
        ),
        HashAlgorithm::Blake3 => ("b3", &["B3SUMS", "b3sums.txt"]),
    };

    let mut candidates = Vec::new();

    if !url.contains('?') {
        candidates.push(format!("{}.{}", url, suffix));
    }

    if let Some((base, _)) = url.rsplit_once('/') {
        let base = format!("{}/", base);
        for manifest in manifests {
            candidates.push(format!("{}{}", base, manifest));
        }
    }

    candidates
}

fn extract_hash(manifest: &str, algorithm: HashAlgorithm, filename: &str) -> Option<String> {
    let expected_len = match algorithm {
        HashAlgorithm::Sha256 => 64,
        HashAlgorithm::Sha512 => 128,
        HashAlgorithm::Blake3 => 64,
    };

    let is_hex = |s: &str| s.len() == expected_len && s.bytes().all(|b| b.is_ascii_hexdigit());
    let matches_name = |candidate: &str| {
        if filename.contains('*') || filename.contains('?') {
            wildcard_match(filename, candidate)
        } else {
            candidate == filename
        }
    };

    for line in manifest.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // GNU: <hex>  <file>  or  <hex> *<file>
        let mut parts = line.split_whitespace();
        if let (Some(first), Some(second)) = (parts.next(), parts.next()) {
            if is_hex(first) && matches_name(second.trim_start_matches('*')) {
                return Some(first.to_ascii_lowercase());
            }
        }

        // BSD: SHA256 (file) = <hex>
        if let Some((name_part, hash_part)) = line.rsplit_once('=') {
            let hash = hash_part.trim();
            let name = name_part
                .trim()
                .rsplit_once('(')
                .and_then(|(_, rest)| rest.strip_suffix(')'))
                .map(str::trim)
                .unwrap_or("");

            if is_hex(hash) && matches_name(name) {
                return Some(hash.to_ascii_lowercase());
            }
        }

        // Bare hash file.
        if is_hex(line) {
            return Some(line.to_ascii_lowercase());
        }
    }

    None
}

fn verify_signed_manifest(
    manifest_url: &str,
    body: &str,
    gpg: &str,
    options: &FetchOptions,
) -> Result<String, String> {
    let ctx = GpgContext::new(gpg, options)?;
    let manifest_path = ctx.work.join("manifest");
    fs::write(&manifest_path, body).map_err(|e| e.to_string())?;

    if body.starts_with("-----BEGIN PGP SIGNED MESSAGE-----") {
        ctx.verify_signed(&manifest_path)?;
        Ok(sign_payload(body))
    } else {
        let sig_path = ctx.work.join("manifest.asc");
        let signature = fetch_http_text(&format!("{}.asc", manifest_url), options)?;
        fs::write(&sig_path, signature).map_err(|e| e.to_string())?;
        ctx.verify_detached(&sig_path, &manifest_path)?;
        Ok(body.to_string())
    }
}

fn check_gpg_status(output: &std::process::Output, expected: &str) -> Result<(), String> {
    if !output.status.success() {
        return Err(format!(
            "gpg verification failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    if expected.starts_with("http://") || expected.starts_with("https://") {
        return Ok(());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let fingerprints: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.strip_prefix("[GNUPG:] VALIDSIG "))
        .flat_map(|rest| rest.split_whitespace())
        .filter(|token| token.len() == 40 && token.bytes().all(|b| b.is_ascii_hexdigit()))
        .collect();

    if fingerprints
        .iter()
        .any(|fpr| fpr.eq_ignore_ascii_case(expected))
    {
        Ok(())
    } else {
        Err(format!(
            "signature fingerprint(s) {:?} do not match expected {}",
            fingerprints, expected
        ))
    }
}


fn sign_payload(body: &str) -> String {
    let mut payload = String::new();
    let mut in_payload = false;

    for line in body.lines() {
        if line.starts_with("-----BEGIN PGP SIGNATURE-----") {
            break;
        }
        if in_payload {
            payload.push_str(line.trim_end_matches('\r'));
            payload.push('\n');
        } else if line.trim().is_empty() {
            in_payload = true;
        }
    }

    payload
}

fn download_to_path(url: &str, path: &Path, options: &FetchOptions) -> Result<(), String> {
    run_command(
        "curl",
        &[
            OsString::from("-fsSL"),
            OsString::from("--proto"),
            OsString::from("=http,https"),
            OsString::from("--proto-redir"),
            OsString::from("=http,https"),
            OsString::from("--connect-timeout"),
            OsString::from("30"),
            OsString::from("--max-time"),
            OsString::from(options.timeout_secs.to_string()),
            OsString::from("-o"),
            path.as_os_str().to_os_string(),
            OsString::from("--"),
            OsString::from(url),
        ],
        &[],
    )?;
    Ok(())
}

fn verify_expected_hash(
    path: &Path,
    expected: &ExpectedHash,
    options: &FetchOptions,
) -> Result<LockedHash, String> {
    match expected {
        ExpectedHash::Verify(locked) => {
            let actual = compute_hash(path, locked.algorithm)?;

            if options.verify_hashes && !actual.eq_ignore_ascii_case(&locked.value) {
                return Err(format!(
                    "checksum mismatch for '{}': expected {}, got {}",
                    path.display(),
                    locked.value,
                    actual
                ));
            }

            Ok(LockedHash {
                algorithm: locked.algorithm,
                value: actual,
            })
        }
        ExpectedHash::TrustFirstUse(algorithm) => Ok(LockedHash {
            algorithm: *algorithm,
            value: compute_hash(path, *algorithm)?,
        }),
        ExpectedHash::VerifyTarballSig { .. } => Err(
            "detached signature verification is not supported for local sources".to_string(),
        ),
    }
}

fn finalize_expected_hash(
    path: &Path,
    expected: &ExpectedHash,
    destination: &Path,
    index: usize,
    options: &FetchOptions,
) -> Result<LockedHash, String> {
    match expected {
        ExpectedHash::Verify(_) | ExpectedHash::TrustFirstUse(_) => {
            verify_expected_hash(path, expected, options)
        }
        ExpectedHash::VerifyTarballSig {
            algorithm,
            sig_urls,
            gpg,
            allow_trust_first_use: allow_tofu,
        } => {
            match download_first_signature(sig_urls, destination, index, options)? {
                Some(sig_path) => {
                    let result = verify_detached_signature(&sig_path, path, gpg, options);
                    let _ = fs::remove_file(&sig_path);
                    result?;

                    Ok(LockedHash {
                        algorithm: *algorithm,
                        value: compute_hash(path, *algorithm)?,
                    })
                }
                None if *allow_tofu => {
                    ui::warn(format!(
                        "no signature found at {:?}; pinning the local hash because --force is set (trust-on-first-use)",
                        sig_urls
                    ));
                    Ok(LockedHash {
                        algorithm: *algorithm,
                        value: compute_hash(path, *algorithm)?,
                    })
                }
                None => Err(format!(
                    "no signature found at {:?}; provide `gpg`/`hash_url` or pass --force to trust the first download",
                    sig_urls
                )),
            }
        }
    }
}

fn download_first_signature(
    sig_urls: &[String],
    destination: &Path,
    index: usize,
    options: &FetchOptions,
) -> Result<Option<PathBuf>, String> {
    for (attempt, url) in sig_urls.iter().enumerate() {
        let path = destination.join(format!(
            ".graft-sig-{}-{}-{}.part",
            std::process::id(),
            index,
            attempt
        ));

        if download_to_path(url, path.as_path(), options).is_ok() {
            return Ok(Some(path));
        }

        let _ = fs::remove_file(&path);
    }

    Ok(None)
}

// GPG

struct GpgContext {
    work: PathBuf,
    home: Option<PathBuf>,
    expected: String,
}

impl GpgContext {
    fn new(gpg: &str, options: &FetchOptions) -> Result<Self, String> {
        let work = std::env::temp_dir().join(format!(
            "graft-gpg-{}-{}",
            std::process::id(),
            crate::db::now_unix()
        ));
        fs::create_dir_all(&work).map_err(|e| e.to_string())?;

        let mut home = None;

        if gpg.starts_with("http://") || gpg.starts_with("https://") {
            let h = work.join("home");
            fs::create_dir_all(&h).map_err(|e| e.to_string())?;
            fs::set_permissions(&h, fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;

            let key = work.join("key.asc");
            download_to_path(gpg, &key, options)?;
            run_command(
                "gpg",
                &[
                    OsString::from("--homedir"),
                    h.as_os_str().to_os_string(),
                    OsString::from("--batch"),
                    OsString::from("--import"),
                    key.as_os_str().to_os_string(),
                ],
                &[],
            )?;

            home = Some(h);
        }

        Ok(Self {
            work,
            home,
            expected: gpg.to_string(),
        })
    }

    fn verify_detached(&self, sig: &Path, data: &Path) -> Result<(), String> {
        let output = self
            .command()
            .arg("--verify")
            .arg(sig)
            .arg(data)
            .output()
            .map_err(|e| format!("failed to run gpg: {}", e))?;
        check_gpg_status(&output, &self.expected)
    }

    fn verify_signed(&self, manifest: &Path) -> Result<(), String> {
        let output = self
            .command()
            .arg("--verify")
            .arg(manifest)
            .output()
            .map_err(|e| format!("failed to run gpg: {}", e))?;
        check_gpg_status(&output, &self.expected)
    }

    fn command(&self) -> Command {
        let mut command = Command::new("gpg");
        command
            .arg("--batch")
            .arg("--no-tty")
            .arg("--status-fd")
            .arg("1");
        if let Some(home) = &self.home {
            command.arg("--homedir").arg(home);
        }
        command
    }
}

impl Drop for GpgContext {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.work);
    }
}

fn verify_detached_signature(
    sig_path: &Path,
    data_path: &Path,
    gpg: &str,
    options: &FetchOptions,
) -> Result<(), String> {
    let ctx = GpgContext::new(gpg, options)?;
    ctx.verify_detached(sig_path, data_path)
}

