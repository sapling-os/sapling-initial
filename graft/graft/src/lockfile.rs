use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::db::*;
use crate::graft::{HashAlgorithm, SemanticVersion};

pub const LOCKFILE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockedKind {
    Http,
    File,
    Local,
    Git,
}

impl LockedKind {
    fn as_str(self) -> &'static str {
        match self {
            LockedKind::Http => "http",
            LockedKind::File => "file",
            LockedKind::Local => "local",
            LockedKind::Git => "git",
        }
    }

    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "http" => Ok(LockedKind::Http),
            "file" => Ok(LockedKind::File),
            "local" => Ok(LockedKind::Local),
            "git" => Ok(LockedKind::Git),
            other => Err(format!("unknown source kind '{}'", other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedHash {
    pub algorithm: HashAlgorithm,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedSource {
    pub kind: LockedKind,
    pub url: String,
    pub hash: Option<LockedHash>,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedPackage {
    pub version: SemanticVersion,
    pub sources: Vec<LockedSource>,
}

#[derive(Debug, Default, Clone)]
pub struct Lockfile {
    pub packages: BTreeMap<String, LockedPackage>,
}

fn alg_str(a: HashAlgorithm) -> &'static str {
    match a {
        HashAlgorithm::Sha256 => "sha256",
        HashAlgorithm::Sha512 => "sha512",
        HashAlgorithm::Blake3 => "blake3",
    }
}

fn parse_alg(s: &str) -> Result<HashAlgorithm, String> {
    match s {
        "sha256" => Ok(HashAlgorithm::Sha256),
        "sha512" => Ok(HashAlgorithm::Sha512),
        "blake3" => Ok(HashAlgorithm::Blake3),
        other => Err(format!("unknown hash algorithm '{}'", other)),
    }
}

impl Lockfile {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(contents) => {
                Self::parse(&contents).map_err(|e| format!("{}: {}", path.display(), e))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("failed to read '{}': {}", path.display(), e)),
        }
    }

    pub fn parse(input: &str) -> Result<Self, String> {
        let mut lock = Lockfile::default();
        let mut saw_version = false;

        for (i, raw) in input.lines().enumerate() {
            let line_num = i + 1;
            let line = raw.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }

            let fields: Vec<&str> = line.split('\t').collect();

            match fields[0] {
                "v" => {
                    if fields.len() != 2 {
                        return Err(format!("line {}: malformed version record", line_num));
                    }
                    let version: u32 = fields[1].parse().map_err(|_| {
                        format!("line {}: invalid lock version '{}'", line_num, fields[1])
                    })?;
                    if version != LOCKFILE_VERSION {
                        return Err(format!(
                            "line {}: unsupported lockfile version {}",
                            line_num, version
                        ));
                    }
                    saw_version = true;
                }
                "pkg" => {
                    if fields.len() != 3 {
                        return Err(format!("line {}: malformed package record", line_num));
                    }
                    let name = unescape_str(fields[1]);
                    let version =
                        parse_semver(fields[2]).map_err(|e| format!("line {}: {}", line_num, e))?;

                    if lock
                        .packages
                        .insert(
                            name.clone(),
                            LockedPackage {
                                version,
                                sources: Vec::new(),
                            },
                        )
                        .is_some()
                    {
                        return Err(format!("line {}: duplicate package '{}'", line_num, name));
                    }
                }
                "src" => {
                    if fields.len() != 8 {
                        return Err(format!("line {}: malformed source record", line_num));
                    }
                    let name = unescape_str(fields[1]);
                    let index: usize = fields[2].parse().map_err(|_| {
                        format!("line {}: invalid source index '{}'", line_num, fields[2])
                    })?;
                    let kind = LockedKind::parse(fields[3])
                        .map_err(|e| format!("line {}: {}", line_num, e))?;
                    let url = unescape_str(fields[4]);

                    let algorithm = if fields[5] == "-" {
                        None
                    } else {
                        Some(
                            parse_alg(fields[5])
                                .map_err(|e| format!("line {}: {}", line_num, e))?,
                        )
                    };
                    let value = if fields[6] == "-" {
                        None
                    } else {
                        Some(fields[6].to_string())
                    };
                    let commit = if fields[7] == "-" {
                        None
                    } else {
                        Some(fields[7].to_string())
                    };

                    let hash = match (algorithm, value) {
                        (Some(algorithm), Some(value)) => Some(LockedHash { algorithm, value }),
                        (None, None) => None,
                        _ => {
                            return Err(format!(
                                "line {}: incomplete hash record (algorithm and value must both be set or both be '-')",
                                line_num
                            ));
                        }
                    };

                    let pkg = lock.packages.get_mut(&name).ok_or_else(|| {
                        format!("line {}: source for unknown package '{}'", line_num, name)
                    })?;

                    if index != pkg.sources.len() {
                        return Err(format!(
                            "line {}: source index {} out of order (expected {})",
                            line_num,
                            index,
                            pkg.sources.len()
                        ));
                    }

                    pkg.sources.push(LockedSource {
                        kind,
                        url,
                        hash,
                        commit,
                    });
                }
                other => {
                    return Err(format!("line {}: unknown record '{}'", line_num, other));
                }
            }
        }

        if !saw_version {
            return Err("lockfile is missing a version header".to_string());
        }

        Ok(lock)
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("# graft lockfile v1 - generated, do not edit\n");
        out.push_str(&format!("v\t{}\n", LOCKFILE_VERSION));

        for (name, pkg) in &self.packages {
            out.push_str(&format!(
                "pkg\t{}\t{}\n",
                escape_str(name),
                format_semver(&pkg.version)
            ));

            for (index, src) in pkg.sources.iter().enumerate() {
                let alg = src
                    .hash
                    .as_ref()
                    .map(|h| alg_str(h.algorithm))
                    .unwrap_or("-");
                let hash = src.hash.as_ref().map(|h| h.value.as_str()).unwrap_or("-");
                let commit = src.commit.as_deref().unwrap_or("-");

                out.push_str(&format!(
                    "src\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    escape_str(name),
                    index,
                    src.kind.as_str(),
                    escape_str(&src.url),
                    alg,
                    hash,
                    commit
                ));
            }
        }

        out
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));

        create_dir_all_durable(parent)
            .map_err(|e| format!("failed to create '{}': {}", parent.display(), e))?;

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(".graft.lock");
        let tmp = parent.join(format!(".{}.tmp.{}", file_name, std::process::id()));

        if let Err(e) = write_file_durable(&tmp, self.serialize().as_bytes()) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("failed to write '{}': {}", tmp.display(), e));
        }

        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("failed to replace '{}': {}", path.display(), e));
        }

        sync_dir(parent).map_err(|e| format!("failed to sync '{}': {}", parent.display(), e))?;
        Ok(())
    }

    pub fn package(&self, name: &str) -> Option<&LockedPackage> {
        self.packages.get(name)
    }

    pub fn source(
        &self,
        name: &str,
        version: &SemanticVersion,
        index: usize,
    ) -> Option<&LockedSource> {
        self.packages
            .get(name)
            .filter(|p| &p.version == version)
            .and_then(|p| p.sources.get(index))
    }

    pub fn set_version(&mut self, name: &str, version: SemanticVersion) {
        match self.packages.get_mut(name) {
            Some(pkg) if pkg.version == version => {}
            Some(pkg) => {
                pkg.version = version;
                pkg.sources.clear();
            }
            None => {
                self.packages.insert(
                    name.to_string(),
                    LockedPackage {
                        version,
                        sources: Vec::new(),
                    },
                );
            }
        }
    }

    pub fn set_source(
        &mut self,
        name: &str,
        index: usize,
        source: LockedSource,
    ) -> Result<(), String> {
        let pkg = self.packages.get_mut(name).ok_or_else(|| {
            format!(
                "internal error: version for '{}' not set before source",
                name
            )
        })?;

        if index > pkg.sources.len() {
            return Err(format!(
                "internal error: source index {} skips ahead for '{}'",
                index, name
            ));
        }

        if index == pkg.sources.len() {
            pkg.sources.push(source);
        } else {
            pkg.sources[index] = source;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_special_characters() {
        let mut lock = Lockfile::default();
        lock.set_version(
            "weird\tname\nwith newline",
            SemanticVersion::new(vec![1, 2, 3]),
        );
        lock.set_source(
            "weird\tname\nwith newline",
            0,
            LockedSource {
                kind: LockedKind::Http,
                url: "https://example.org/a\tb.tar.gz".to_string(),
                hash: Some(LockedHash {
                    algorithm: HashAlgorithm::Sha256,
                    value: "abc123".to_string(),
                }),
                commit: None,
            },
        )
        .unwrap();

        let text = lock.serialize();
        let parsed = Lockfile::parse(&text).expect("round-trip should parse");
        assert_eq!(parsed.packages, lock.packages);
    }

    #[test]
    fn rejects_out_of_order_sources() {
        let text = "v\t1\npkg\tp\t1\nsrc\tp\t1\thttp\thttps://x\t-\t-\t-\n";
        assert!(Lockfile::parse(text).is_err());
    }

    #[test]
    fn missing_file_is_empty() {
        let path = std::env::temp_dir().join("graft-lock-does-not-exist");
        let _ = fs::remove_file(&path);
        assert!(Lockfile::load(&path).unwrap().packages.is_empty());
    }
}
