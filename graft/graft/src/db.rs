use crate::graft::{Dependency, PackageVersion, SemanticVersion};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallReason {
    Explicit,
    Dependency,
}

#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub name: String,
    pub version: SemanticVersion,
    pub description: Option<String>,
    pub website: Option<String>,
    pub license: Option<String>,
    pub reason: InstallReason,
    pub deps: Vec<Dependency>,
    pub installed_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Regular,
    Directory,
    Symlink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedFile {
    pub kind: FileKind,
    pub sha256: Option<String>,
    pub path: PathBuf,
}
impl TrackedFile {
    fn serialize_file_line(&self) -> String {
        let kind_char = match self.kind {
            FileKind::Regular => 'F',
            FileKind::Directory => 'D',
            FileKind::Symlink => 'L',
        };

        let hash_col = self.sha256.as_deref().unwrap_or("-");
        let escaped_path = escape_str(&self.path.to_string_lossy());

        format!("{}\t{}\t{}", kind_char, hash_col, escaped_path)
    }
}

#[derive(Debug)]
pub enum DbError {
    Io(io::Error),
    NotFound(String),
    CorruptRecord { pkg: String, detail: String },
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Io(e) => write!(f, "database I/O error: {}", e),
            DbError::NotFound(pkg) => write!(f, "package '{}' is not installed", pkg),
            DbError::CorruptRecord { pkg, detail } => {
                write!(f, "corrupt database entry for '{}': {}", pkg, detail)
            }
        }
    }
}

impl std::error::Error for DbError {}

impl From<io::Error> for DbError {
    fn from(e: io::Error) -> Self {
        DbError::Io(e)
    }
}

pub struct Database {
    root: PathBuf,
    installed_dir: PathBuf,
    tmp_dir: PathBuf,
}

impl Database {
    pub fn open(root: &Path, db_directory: &Path) -> Self {
        let base = if root == Path::new("/") {
            db_directory.to_path_buf()
        } else {
            let rel_db = db_directory.strip_prefix("/").unwrap_or(db_directory);
            root.join(rel_db)
        };

        Self {
            root: root.to_path_buf(),
            installed_dir: base.join("installed"),
            tmp_dir: base.join("tmp"),
        }
    }

    pub fn is_installed(&self, name: &str) -> bool {
        self.installed_dir.join(name).join("manifest").is_file()
    }

    pub fn get(&self, name: &str) -> Result<InstalledPackage, DbError> {
        let manifest_path = self.installed_dir.join(name).join("manifest");
        if !manifest_path.exists() {
            return Err(DbError::NotFound(name.to_string()));
        }
        let content = fs::read_to_string(&manifest_path)?;
        parse_manifest(name, &content)
    }

    pub fn tmp_dir(&self) -> &Path {
        self.tmp_dir.as_path()
    }

    pub fn list_all(&self) -> Result<Vec<InstalledPackage>, DbError> {
        if !self.installed_dir.exists() {
            return Ok(Vec::new());
        }

        let mut packages = Vec::new();
        for entry in fs::read_dir(&self.installed_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let manifest_path = entry.path().join("manifest");
            if manifest_path.is_file() {
                let content = fs::read_to_string(&manifest_path)?;
                packages.push(parse_manifest(&dir_name, &content)?);
            }
        }

        packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(packages)
    }

    pub fn files(&self, name: &str) -> Result<Vec<TrackedFile>, DbError> {
        let files_path = self.installed_dir.join(name).join("files");
        if !files_path.exists() {
            return Err(DbError::NotFound(name.to_string()));
        }

        let reader = BufReader::new(File::open(&files_path)?);
        let mut tracked = Vec::new();

        for (idx, line) in reader.lines().enumerate() {
            let line = line?;
            if line.is_empty() {
                continue;
            }
            tracked.push(parse_file_line(name, idx + 1, &line)?);
        }

        Ok(tracked)
    }

    pub fn owns(&self, query_path: &Path) -> Result<Option<(String, TrackedFile)>, DbError> {
        if !self.installed_dir.exists() {
            return Ok(None);
        }

        let stripped = query_path.strip_prefix(&self.root).unwrap_or(query_path);
        let target = stripped.strip_prefix("/").unwrap_or(stripped);

        for entry in fs::read_dir(&self.installed_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let pkg_name = entry.file_name().to_string_lossy().into_owned();
            let files_path = entry.path().join("files");
            if !files_path.is_file() {
                continue;
            }

            let reader = BufReader::new(File::open(&files_path)?);
            for (idx, line) in reader.lines().enumerate() {
                let line = line?;
                if line.is_empty() {
                    continue;
                }
                let record = parse_file_line(&pkg_name, idx + 1, &line)?;
                if record.path == target {
                    return Ok(Some((pkg_name, record)));
                }
            }
        }

        Ok(None)
    }

    pub fn reverse_deps(&self, target: &str) -> Result<Vec<String>, DbError> {
        let mut required_by = Vec::new();
        for pkg in self.list_all()? {
            if pkg.name != target && pkg.deps.iter().any(|d| d.name == target) {
                required_by.push(pkg.name);
            }
        }
        Ok(required_by)
    }

    pub fn commit_install(
        &self,
        pkg: &InstalledPackage,
        files: &[TrackedFile],
        txn_dir: &Path,
    ) -> Result<(), DbError> {
        create_dir_all_durable(self.installed_dir.as_path())?;
        create_dir_all_durable(self.tmp_dir.as_path())?;
        create_dir_all_durable(txn_dir)?;

        let stage_dir = txn_dir.join("db-stage");
        let backup_dir = txn_dir.join("db-backup");
        let marker = txn_dir.join("commit-started");

        if stage_dir.exists() {
            fs::remove_dir_all(&stage_dir)?;
        }
        if backup_dir.exists() {
            fs::remove_dir_all(&backup_dir)?;
        }

        create_dir_all_durable(stage_dir.as_path())?;

        write_file_durable(
            stage_dir.join("manifest").as_path(),
            serialize_manifest(pkg).as_bytes(),
        )?;

        let mut files_writer = BufWriter::new(File::create(stage_dir.join("files"))?);
        for f in files {
            writeln!(files_writer, "{}", f.serialize_file_line())?;
        }
        files_writer.flush()?;
        files_writer.get_ref().sync_all()?;
        drop(files_writer);

        sync_dir(stage_dir.as_path())?;

        write_file_durable(marker.as_path(), b"")?;
        sync_dir(txn_dir)?;

        let result = self.commit_renames(pkg, stage_dir.as_path(), backup_dir.as_path(), txn_dir);

        if result.is_err() {
            let _ = fs::remove_file(&marker);
            let _ = sync_dir(txn_dir);
        }

        result
    }

    fn commit_renames(
        &self,
        pkg: &InstalledPackage,
        stage_dir: &Path,
        backup_dir: &Path,
        txn_dir: &Path,
    ) -> Result<(), DbError> {
        let final_dir = self.installed_dir.join(&pkg.name);

        if final_dir.exists() {
            if backup_dir.exists() {
                fs::remove_dir_all(backup_dir)?;
                sync_dir(txn_dir)?;
            }

            if let Err(e) = fs::rename(&final_dir, backup_dir) {
                return Err(DbError::Io(e));
            }

            if let Err(e) = sync_dir(self.installed_dir.as_path()).and_then(|_| sync_dir(txn_dir)) {
                let _ = fs::rename(backup_dir, &final_dir);
                let _ = sync_dir(self.installed_dir.as_path());
                let _ = sync_dir(txn_dir);
                return Err(DbError::Io(e));
            }
        }

        if let Err(e) = fs::rename(stage_dir, &final_dir) {
            if backup_dir.exists() {
                let _ = fs::rename(backup_dir, &final_dir);
                let _ = sync_dir(self.installed_dir.as_path());
                let _ = sync_dir(txn_dir);
            }
            return Err(DbError::Io(e));
        }

        if let Err(e) = sync_dir(self.installed_dir.as_path()).and_then(|_| sync_dir(txn_dir)) {
            let _ = fs::rename(&final_dir, stage_dir);

            if backup_dir.exists() {
                let _ = fs::rename(backup_dir, &final_dir);
            }

            let _ = sync_dir(self.installed_dir.as_path());
            let _ = sync_dir(txn_dir);
            return Err(DbError::Io(e));
        }

        if backup_dir.exists() {
            let _ = fs::remove_dir_all(backup_dir);
            let _ = sync_dir(txn_dir);
        }

        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<(), DbError> {
        let pkg_dir = self.installed_dir.join(name);
        if !pkg_dir.exists() {
            return Err(DbError::NotFound(name.to_string()));
        }

        fs::remove_dir_all(pkg_dir)?;
        sync_dir(self.installed_dir.as_path())?;
        Ok(())
    }

    pub fn tracked_dirs(&self) -> Result<HashSet<PathBuf>, DbError> {
        let mut dirs = HashSet::new();

        if !self.installed_dir.exists() {
            return Ok(dirs);
        }

        for entry in fs::read_dir(&self.installed_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }

            let files_path = entry.path().join("files");
            if !files_path.is_file() {
                continue;
            }

            let pkg_name = entry.file_name().to_string_lossy().into_owned();
            let reader = BufReader::new(File::open(&files_path)?);

            for (idx, line) in reader.lines().enumerate() {
                let line = line?;
                if line.is_empty() {
                    continue;
                }

                let record = parse_file_line(&pkg_name, idx + 1, &line)?;
                if record.kind == FileKind::Directory {
                    dirs.insert(record.path);
                }
            }
        }

        Ok(dirs)
    }

    pub fn is_referenced_by_others(
        &self,
        query_path: &Path,
        exclude_pkg: &str,
    ) -> Result<bool, DbError> {
        if !self.installed_dir.exists() {
            return Ok(false);
        }

        for entry in fs::read_dir(&self.installed_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }

            let pkg_name = entry.file_name().to_string_lossy().into_owned();
            if pkg_name == exclude_pkg {
                continue;
            }

            let files_path = entry.path().join("files");
            if !files_path.is_file() {
                continue;
            }

            let reader = BufReader::new(File::open(&files_path)?);

            for (idx, line) in reader.lines().enumerate() {
                let line = line?;
                if line.is_empty() {
                    continue;
                }

                let record = parse_file_line(&pkg_name, idx + 1, &line)?;

                if record.path == query_path || record.path.starts_with(query_path) {
                    return Ok(true);
                }
            }
        }

        Ok(false)
    }

    pub fn file_owner_index(&self) -> Result<HashMap<PathBuf, String>, DbError> {
        let mut indices = HashMap::new();
        if !self.installed_dir.exists() {
            return Ok(indices);
        }

        for entry in fs::read_dir(self.installed_dir.as_path())? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }

            let pkg_name = entry.file_name().to_string_lossy().into_owned();
            let files_path = entry.path().join("files");
            if !files_path.is_file() {
                continue;
            }

            let reader = BufReader::new(File::open(files_path)?);
            for (i, line) in reader.lines().enumerate() {
                let line = line?;
                if line.is_empty() {
                    continue;
                }

                let record = parse_file_line(&pkg_name, i + 1, &line)?;
                if record.kind == FileKind::Directory {
                    continue;
                }

                indices.entry(record.path).or_insert(pkg_name.clone());
            }
        }

        Ok(indices)
    }

    pub fn uninstall(&self, name: &str) -> Result<(), DbError> {
        let files = self.files(name)?;
        let mut touched_dirs: HashSet<PathBuf> = HashSet::new();

        for file in files.iter().filter(|f| f.kind != FileKind::Directory) {
            if self.is_referenced_by_others(&file.path, name)? {
                continue;
            }

            let path = self.root.join(&file.path);
            match fs::remove_file(&path) {
                Ok(()) => {
                    if let Some(parent) = path.parent() {
                        touched_dirs.insert(parent.to_path_buf());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(DbError::Io(e)),
            }
        }

        let mut dirs: Vec<&TrackedFile> = files
            .iter()
            .filter(|f| f.kind == FileKind::Directory)
            .collect();

        dirs.sort_by_key(|f| std::cmp::Reverse(f.path.components().count()));

        for dir in dirs {
            if self.is_referenced_by_others(&dir.path, name)? {
                continue;
            }

            let path = self.root.join(&dir.path);
            match fs::remove_dir(&path) {
                Ok(()) => {
                    if let Some(parent) = path.parent() {
                        touched_dirs.insert(parent.to_path_buf());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {}
                Err(e) => return Err(DbError::Io(e)),
            }
        }

        for dir in touched_dirs {
            match sync_dir(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(DbError::Io(e)),
            }
        }

        self.remove(name)
    }

    pub fn orphaned_dependencies(&self) -> Result<Vec<String>, DbError> {
        let packages = self.list_all()?;

        let mut reachable: HashSet<String> = HashSet::new();
        let mut stack: Vec<String> = packages
            .iter()
            .filter(|pkg| pkg.reason == InstallReason::Explicit)
            .map(|pkg| pkg.name.clone())
            .collect();

        while let Some(name) = stack.pop() {
            if !reachable.insert(name.clone()) {
                continue;
            }

            if let Ok(pkg) = self.get(&name) {
                for dep in &pkg.deps {
                    if !reachable.contains(&dep.name) {
                        stack.push(dep.name.clone());
                    }
                }
            }
        }

        let mut orphans: Vec<String> = packages
            .into_iter()
            .filter(|pkg| pkg.reason == InstallReason::Dependency)
            .filter(|pkg| !reachable.contains(&pkg.name))
            .map(|pkg| pkg.name)
            .collect();

        orphans.sort();
        Ok(orphans)
    }

    pub fn protected_paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();

        for path in [&self.installed_dir, &self.tmp_dir] {
            if let Ok(relative) = path.strip_prefix(&self.root) {
                paths.push(relative.to_path_buf());
            }
        }

        paths
    }

    pub fn root_path(&self) -> &Path {
        self.root.as_path()
    }

    pub fn installed_dir(&self) -> &Path {
        self.installed_dir.as_path()
    }
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn serialize_manifest(pkg: &InstalledPackage) -> String {
    let mut out = String::new();
    out.push_str(&format!("name={}\n", escape_str(&pkg.name)));
    out.push_str(&format!("version={}\n", format_semver(&pkg.version)));

    if let Some(ref desc) = pkg.description {
        out.push_str(&format!("description={}\n", escape_str(desc)));
    }
    if let Some(ref web) = pkg.website {
        out.push_str(&format!("website={}\n", escape_str(web)));
    }
    if let Some(ref lic) = pkg.license {
        out.push_str(&format!("license={}\n", escape_str(lic)));
    }

    let reason_str = match pkg.reason {
        InstallReason::Explicit => "explicit",
        InstallReason::Dependency => "dependency",
    };
    out.push_str(&format!("reason={}\n", reason_str));
    out.push_str(&format!("installed_at={}\n", pkg.installed_at));

    for dep in &pkg.deps {
        out.push_str(&format!(
            "dep={} {}\n",
            escape_str(&dep.name),
            format_pkg_version(&dep.version)
        ));
    }

    out
}

fn parse_manifest(pkg_hint: &str, input: &str) -> Result<InstalledPackage, DbError> {
    let mut name: Option<String> = None;
    let mut version: Option<SemanticVersion> = None;
    let mut description: Option<String> = None;
    let mut website: Option<String> = None;
    let mut license: Option<String> = None;
    let mut reason: Option<InstallReason> = None;
    let mut installed_at: Option<u64> = None;
    let mut deps: Vec<Dependency> = Vec::new();

    for (idx, line) in input.lines().enumerate() {
        let line_num = idx + 1;
        if line.trim().is_empty() {
            continue;
        }

        let (key, raw_val) = line.split_once('=').ok_or_else(|| DbError::CorruptRecord {
            pkg: pkg_hint.to_string(),
            detail: format!("line {}: expected 'key=value'", line_num),
        })?;

        match key {
            "name" => name = Some(unescape_str(raw_val)),
            "version" => {
                let v = parse_semver(raw_val).map_err(|msg| DbError::CorruptRecord {
                    pkg: pkg_hint.to_string(),
                    detail: format!("line {}: invalid version '{}': {}", line_num, raw_val, msg),
                })?;
                version = Some(v);
            }
            "description" => description = Some(unescape_str(raw_val)),
            "website" => website = Some(unescape_str(raw_val)),
            "license" => license = Some(unescape_str(raw_val)),
            "reason" => {
                reason = match raw_val {
                    "explicit" => Some(InstallReason::Explicit),
                    "dependency" => Some(InstallReason::Dependency),
                    other => {
                        return Err(DbError::CorruptRecord {
                            pkg: pkg_hint.to_string(),
                            detail: format!(
                                "line {}: unknown install reason '{}'",
                                line_num, other
                            ),
                        });
                    }
                };
            }
            "installed_at" => {
                let ts = raw_val.parse::<u64>().map_err(|_| DbError::CorruptRecord {
                    pkg: pkg_hint.to_string(),
                    detail: format!("line {}: invalid timestamp '{}'", line_num, raw_val),
                })?;
                installed_at = Some(ts);
            }
            "dep" => {
                let (dep_name_raw, ver_raw) =
                    raw_val
                        .split_once(' ')
                        .ok_or_else(|| DbError::CorruptRecord {
                            pkg: pkg_hint.to_string(),
                            detail: format!("line {}: invalid dependency '{}'", line_num, raw_val),
                        })?;
                let dep_ver = parse_pkg_version(ver_raw).map_err(|msg| DbError::CorruptRecord {
                    pkg: pkg_hint.to_string(),
                    detail: format!(
                        "line {}: invalid dependency version '{}': {}",
                        line_num, ver_raw, msg
                    ),
                })?;
                deps.push(Dependency {
                    name: unescape_str(dep_name_raw),
                    version: dep_ver,
                });
            }
            other => {
                return Err(DbError::CorruptRecord {
                    pkg: pkg_hint.to_string(),
                    detail: format!("line {}: unknown key '{}'", line_num, other),
                });
            }
        }
    }

    let missing = |field: &str| DbError::CorruptRecord {
        pkg: pkg_hint.to_string(),
        detail: format!("missing required field '{}'", field),
    };

    Ok(InstalledPackage {
        name: name.ok_or_else(|| missing("name"))?,
        version: version.ok_or_else(|| missing("version"))?,
        description,
        website,
        license,
        reason: reason.ok_or_else(|| missing("reason"))?,
        deps,
        installed_at: installed_at.ok_or_else(|| missing("installed_at"))?,
    })
}

fn parse_file_line(pkg: &str, line_num: usize, line: &str) -> Result<TrackedFile, DbError> {
    let mut parts = line.splitn(3, '\t');
    let kind_str = parts.next().ok_or_else(|| DbError::CorruptRecord {
        pkg: pkg.to_string(),
        detail: format!("line {}: missing file kind", line_num),
    })?;
    let hash_str = parts.next().ok_or_else(|| DbError::CorruptRecord {
        pkg: pkg.to_string(),
        detail: format!("line {}: missing hash field", line_num),
    })?;
    let path_str = parts.next().ok_or_else(|| DbError::CorruptRecord {
        pkg: pkg.to_string(),
        detail: format!("line {}: missing path field", line_num),
    })?;

    let kind = match kind_str {
        "F" => FileKind::Regular,
        "D" => FileKind::Directory,
        "L" => FileKind::Symlink,
        other => {
            return Err(DbError::CorruptRecord {
                pkg: pkg.to_string(),
                detail: format!("line {}: unknown file kind '{}'", line_num, other),
            });
        }
    };

    let sha256 = if hash_str == "-" {
        None
    } else {
        Some(hash_str.to_string())
    };

    Ok(TrackedFile {
        kind,
        sha256,
        path: PathBuf::from(unescape_str(path_str)),
    })
}

// Version & String Helpers
pub(crate) fn format_semver(v: &SemanticVersion) -> String {
    if v.components.is_empty() {
        return "0".to_string();
    }
    v.components
        .iter()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

pub(crate) fn parse_semver(s: &str) -> Result<SemanticVersion, String> {
    if s.is_empty() {
        return Err("empty version string".to_string());
    }
    let mut components = Vec::new();
    for part in s.split('.') {
        let num = part
            .parse::<usize>()
            .map_err(|_| format!("non-numeric component '{}'", part))?;
        components.push(num);
    }
    Ok(SemanticVersion::new(components))
}

pub(crate) fn format_pkg_version(pv: &PackageVersion) -> String {
    match pv {
        PackageVersion::Auto(inner) => format!("auto({})", format_pkg_version(inner)),
        PackageVersion::Any => "*".to_string(),
        PackageVersion::Exact(v) => format!("={}", format_semver(v)),
        PackageVersion::Bounded {
            lower_bound,
            upper_bound,
            excluded_versions,
        } => {
            let mut parts = Vec::new();
            if let Some((v, inclusive)) = lower_bound {
                let op = if *inclusive { ">=" } else { ">" };
                parts.push(format!("{}{}", op, format_semver(v)));
            }
            if let Some((v, inclusive)) = upper_bound {
                let op = if *inclusive { "<=" } else { "<" };
                parts.push(format!("{}{}", op, format_semver(v)));
            }
            for ex in excluded_versions {
                parts.push(format!("!={}", format_semver(ex)));
            }
            if parts.is_empty() {
                "*".to_string()
            } else {
                parts.join(",")
            }
        }
    }
}

fn parse_pkg_version(s: &str) -> Result<PackageVersion, String> {
    let s = s.trim();
    if s == "*" {
        return Ok(PackageVersion::Any);
    }
    if let Some(inner) = s
        .strip_prefix("auto(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return Ok(PackageVersion::Auto(Box::new(parse_pkg_version(inner)?)));
    }
    if let Some(ver_str) = s.strip_prefix('=') {
        return Ok(PackageVersion::Exact(parse_semver(ver_str)?));
    }

    let mut lower_bound: Option<(SemanticVersion, bool)> = None;
    let mut upper_bound: Option<(SemanticVersion, bool)> = None;
    let mut excluded_versions: Vec<SemanticVersion> = Vec::new();

    for clause in s.split(',') {
        let clause = clause.trim();
        if let Some(v) = clause.strip_prefix(">=") {
            lower_bound = Some((parse_semver(v)?, true));
        } else if let Some(v) = clause.strip_prefix('>') {
            lower_bound = Some((parse_semver(v)?, false));
        } else if let Some(v) = clause.strip_prefix("<=") {
            upper_bound = Some((parse_semver(v)?, true));
        } else if let Some(v) = clause.strip_prefix('<') {
            upper_bound = Some((parse_semver(v)?, false));
        } else if let Some(v) = clause.strip_prefix("!=") {
            excluded_versions.push(parse_semver(v)?);
        } else {
            return Err(format!("unrecognized version clause '{}'", clause));
        }
    }

    Ok(PackageVersion::Bounded {
        lower_bound,
        upper_bound,
        excluded_versions,
    })
}

pub fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

pub fn unescape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn sync_dir(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

pub(crate) fn sync_parent(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    sync_dir(parent)
}

pub(crate) fn create_dir_all_durable(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        create_dir_all_durable(parent)?;
    }

    match fs::create_dir(path) {
        Ok(()) => sync_parent(path),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
        Err(e) => Err(e),
    }
}

pub(crate) fn write_file_durable(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

fn temp_db(tag: &str) -> (PathBuf, Database) {
    let root: PathBuf =
        std::env::temp_dir().join(format!("graft-db-test-{}-{}", tag, std::process::id()));

    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();

    let db = Database::open(root.as_path(), Path::new("/var/cache/graft/db"));
    (root, db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_line_round_trips_hash() {
        let original = TrackedFile {
            kind: FileKind::Regular,
            sha256: Some(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string(),
            ),
            path: PathBuf::from("usr/bin/tool"),
        };

        let line = original.serialize_file_line();
        let parsed = parse_file_line("pkg", 1, &line).unwrap();

        assert_eq!(parsed, original);
    }

    #[test]
    fn file_line_round_trips_none() {
        let original = TrackedFile {
            kind: FileKind::Symlink,
            sha256: None,
            path: PathBuf::from("usr/lib/link"),
        };

        let line = original.serialize_file_line();
        let parsed = parse_file_line("pkg", 1, &line).unwrap();

        assert_eq!(parsed, original);
    }

    #[test]
    fn commit_install_round_trips_and_removes() {
        let (root, db) = temp_db("commit");

        let pkg = InstalledPackage {
            name: "demo".to_string(),
            version: SemanticVersion::new(vec![1, 0, 0]),
            description: Some("demo package".to_string()),
            website: None,
            license: None,
            reason: InstallReason::Explicit,
            deps: Vec::new(),
            installed_at: 123,
        };

        let files = vec![TrackedFile {
            kind: FileKind::Regular,
            sha256: Some("abc123".to_string()),
            path: PathBuf::from("usr/bin/demo"),
        }];

        let txn = db.tmp_dir().join(".install-txn-test");
        fs::create_dir_all(&txn).unwrap();
        db.commit_install(&pkg, &files, txn.as_path()).unwrap();

        assert!(db.is_installed("demo"));
        assert_eq!(db.get("demo").unwrap().name, "demo");
        assert_eq!(db.files("demo").unwrap(), files);

        db.remove("demo").unwrap();
        assert!(!db.is_installed("demo"));

        let _ = fs::remove_dir_all(&root);
    }
}
