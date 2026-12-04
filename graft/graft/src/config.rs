use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::args::{self, Command};

pub const DEFAULT_CONFIG_PATH: &str = "/etc/graft.toml";
pub const DEFAULT_ROOT: &str = "/";
pub const DEFAULT_GRAFT_FILE_DIR: &str = "/var/cache/graft/";
pub const DEFAULT_DB_DIR: &str = "/var/cache/graft/db/";
pub const DEFAULT_PACKAGE_CACHE_DIR: &str = "/var/cache/graft/pkgs/";
pub const DEFAULT_LOCKFILE_PATH: &str = "/var/cache/graft/.graft.lock";

#[derive(Debug)]
pub struct RuntimeConfig {
    pub force: bool,
    pub no_deps: bool,
    pub update: bool,
    pub verbose: bool,
    pub quiet: bool,
    pub command: Command,
    pub root: PathBuf,
    pub graft_directory: PathBuf,
    pub db_directory: PathBuf,
    pub pkg_cache_directory: PathBuf,
    pub lockfile_path: PathBuf,
    pub env_passthrough: Vec<String>,
}

#[derive(Debug, Default)]
struct FileConfig {
    root: Option<PathBuf>,
    graft_directory: Option<PathBuf>,
    db_directory: Option<PathBuf>,
    pkg_cache_directory: Option<PathBuf>,
    lockfile_path: Option<PathBuf>,
    force: Option<bool>,
    no_deps: Option<bool>,
    quiet: Option<bool>,
    env_passthrough: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy)]
pub struct AvailWeights {
    pub direct_dependents: f64,
    pub transitive_dependents: f64,
    pub metadata_description: f64,
    pub metadata_website: f64,
    pub metadata_license: f64,
    pub recency: f64,
    pub dependency_count: f64,
    pub arch_mismatch: f64,
    pub lib_name: f64,
}

impl Default for AvailWeights {
    fn default() -> Self {
        Self {
            direct_dependents: 10.0,
            transitive_dependents: 2.0,
            metadata_description: 1.0,
            metadata_website: 0.5,
            metadata_license: 0.5,
            recency: 3.0,
            dependency_count: 0.0,
            arch_mismatch: -100.0,
            lib_name: -25.0,
        }
    }
}

pub fn load(cli: args::Config) -> Result<RuntimeConfig, String> {
    load_from(Path::new(DEFAULT_CONFIG_PATH), cli)
}

pub fn load_from(path: &Path, cli: args::Config) -> Result<RuntimeConfig, String> {
    let file_cfg = match fs::read_to_string(path) {
        Ok(contents) => parse_toml(&contents, path)?,
        Err(e) if e.kind() == ErrorKind::NotFound => FileConfig::default(),
        Err(e) => return Err(format!("Failed to read '{}': {}", path.display(), e)),
    };

    let root: PathBuf = cli
        .root
        .or(file_cfg.root)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT));

    let lockfile_path = match file_cfg.lockfile_path {
        Some(p) => under_root(root.as_path(), &p),
        None => under_root(root.as_path(), Path::new(DEFAULT_LOCKFILE_PATH)),
    };


    let env_passthrough = merge_env_passthrough(file_cfg.env_passthrough, cli.env_passthrough)?;

    Ok(RuntimeConfig {
        force: cli.force || file_cfg.force.unwrap_or(false),
        no_deps: cli.no_deps || file_cfg.no_deps.unwrap_or(false),
        quiet: cli.quiet || file_cfg.quiet.unwrap_or(false),
        update: cli.update,
        command: cli.command,
        verbose: cli.verbose,
        root,
        graft_directory: cli
            .graft_directory
            .or(file_cfg.graft_directory)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_GRAFT_FILE_DIR)),
        db_directory: file_cfg
            .db_directory
            .unwrap_or_else(|| PathBuf::from(DEFAULT_DB_DIR)),
        pkg_cache_directory: file_cfg
            .pkg_cache_directory
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PACKAGE_CACHE_DIR)),
        lockfile_path,
        env_passthrough
    })
}

fn parse_toml(input: &str, path: &Path) -> Result<FileConfig, String> {
    let mut cfg = FileConfig::default();
    let mut section: Option<String> = None;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_num = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            let name = line[1..line.len() - 1].trim();
            if name.is_empty() {
                return Err(format!(
                    "{}:{}: empty section header",
                    path.display(),
                    line_num
                ));
            }
            section = Some(name.to_string());
            continue;
        }

        let (key, raw_val) = line.split_once('=').ok_or_else(|| {
            format!(
                "{}:{}: expected 'key = value', found '{}'",
                path.display(),
                line_num,
                line
            )
        })?;

        let key = key.trim();
        let val = raw_val.trim();

        match (section.as_deref(), key) {
            (None | Some("paths"), "lockfile") => {
                let s = parse_string(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.lockfile_path = Some(PathBuf::from(s));

            }
            (None | Some("paths"), "graft_directory") => {
                let s = parse_string(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.graft_directory = Some(PathBuf::from(s));
            }
            (None | Some("paths"), "db_directory") => {
                let s = parse_string(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.db_directory = Some(PathBuf::from(s));
            }
            (None | Some("paths"), "pkg_cache_directory") => {
                let s = parse_string(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.pkg_cache_directory = Some(PathBuf::from(s));
            }
            (None | Some("paths"), "root") => {
                let s = parse_string(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.root = Some(PathBuf::from(s));
            }
            (None | Some("defaults"), "no_deps") => {
                let b = parse_bool(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.no_deps = Some(b);
            }
            (None | Some("defaults"), "force") => {
                let b = parse_bool(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.force = Some(b);
            }
            (None | Some("defaults"), "quiet") => {
                let b = parse_bool(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.quiet = Some(b);
            }
            (None | Some("build"), "env_passthrough") => {
                let vars = parse_string_array(val)
                    .map_err(|e| format!("{}:{}: {}", path.display(), line_num, e))?;
                cfg.env_passthrough = Some(vars);
            }
            (Some(sec), k) => {
                return Err(format!(
                    "{}:{}: unknown key '{}' in section '[{}]'",
                    path.display(),
                    line_num,
                    k,
                    sec
                ));
            }
            (None, k) => {
                return Err(format!(
                    "{}:{}: unknown key '{}'",
                    path.display(),
                    line_num,
                    k
                ));
            }
        }
    }

    Ok(cfg)
}

fn strip_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escape = false;

    for (idx, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && in_double {
            escape = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_double && !in_single {
            return &line[..idx];
        }
    }
    line
}

fn parse_string(raw: &str) -> Result<String, String> {
    if raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2 {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => return Err(format!("invalid escape sequence '\\{}'", other)),
                    None => return Err("trailing backslash in string".into()),
                }
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
        Ok(raw[1..raw.len() - 1].to_string())
    } else {
        Err(format!("expected quoted string, found '{}'", raw))
    }
}

fn parse_string_array(raw: &str) -> Result<Vec<String>, String> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| format!("expected quoted string array, found '{}'", raw))?
        .trim();

    if inner.is_empty() {
        return Ok(Vec::new());
    }

    inner
        .split(',')
        .map(|item| parse_string(item.trim()))
        .collect()
}

fn parse_bool(raw: &str) -> Result<bool, String> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("expected 'true' or 'false', found '{}'", raw)),
    }
}

fn under_root(root: &Path, path: &Path) -> PathBuf {
    if root == Path::new("/") {
        path.to_path_buf()
    } else {
        root.join(path.strip_prefix("/").unwrap_or(path))
    }
}

fn merge_env_passthrough(
    file: Option<Vec<String>>,
    cli: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut merged = Vec::new();

    for name in file.unwrap_or_default().into_iter().chain(cli) {
        validate_env_name(&name)?;
        if !merged.contains(&name) {
            merged.push(name);
        }
    }

    Ok(merged)
}

fn validate_env_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let first = chars
        .next()
        .ok_or_else(|| "environment variable name cannot be empty".to_string())?;

    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("invalid environment variable name '{}'", name));
    }

    Ok(())
}
