use core::option::Option::None;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::fmt::Display;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

#[derive(Debug, Clone)]
pub struct GraftFile {
    pub metadata: PackageMetadata,
    pub deps: Vec<Dependency>,
    pub make_deps: Vec<Dependency>,
    pub bootstrap_deps: HashMap<Dependency, Dependency>,
    pub sources: Vec<Source>,
    pub prep_cmds: Vec<String>,
    pub build_cmds: Vec<String>,
    pub install_cmds: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PackageMetadata {
    pub name: String,
    pub description: Option<String>,
    pub website: Option<String>,
    pub license: Option<String>, // parser accepts both `license` and `licence`
    pub version: PackageVersion,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub index_url: Option<SourceUri>,
    pub index_match: Vec<String>, // e.g., ["hello-{1}.{2}.tar.gz", "hello-{1}.{2}.{3}.tar.gz"]
    pub source_url: SourceUri,
    pub source_match: Option<String>, // optional filename template when source_url is a directory
    pub gpg: Option<String>,          // GPG key fingerprint or key URL
    pub hash: Option<Checksum>, // None when source_url is git+ (pinned by commit hash in lockfile)
    pub hash_url: Option<String>,
    pub hash_match: Option<String>
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceUri {
    pub scheme: SourceScheme,
    pub url: String,
    pub git_ref: Option<GitRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceScheme {
    Http,  // http:// or https:// (download + extract archive)
    Git,   // git+http:// or git+https:// (clone repository)
    File,  // file+http:// or file+https:// (download raw file without extracting)
    Local, // local file/patch bundled alongside the .graft file
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GitRef {
    Tag(String),
    Branch(String),
    Commit(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Checksum {
    Auto {
        algorithm: Option<HashAlgorithm>, // defaults to Sha256 if hash_algorithm is omitted
    },
    Explicit {
        algorithm: HashAlgorithm,
        value: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HashAlgorithm {
    #[default]
    Sha256,
    Sha512,
    Blake3,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PackageVersion {
    Auto(Box<PackageVersion>), // wraps Any or Bounded; resolves to Exact in .graft.lock
    Any,
    Exact(SemanticVersion),
    Bounded {
        lower_bound: Option<(SemanticVersion, bool)>, // true = inclusive (>=), false = exclusive (>)
        upper_bound: Option<(SemanticVersion, bool)>, // true = inclusive (<=), false = exclusive (<)
        excluded_versions: Vec<SemanticVersion>,
    },
}

#[derive(Debug, Clone)]
pub struct SemanticVersion {
    pub components: Vec<usize>, // maps directly to {1}, {2}, {3}, ...
}

impl SemanticVersion {
    pub fn new(components: Vec<usize>) -> Self {
        Self { components }
    }

    fn normalized(&self) -> &[usize] {
        let end = self
            .components
            .iter()
            .rposition(|&x| x != 0)
            .map_or(0, |idx| idx + 1);
        &self.components[..end]
    }
}

impl PartialEq for SemanticVersion {
    fn eq(&self, other: &Self) -> bool {
        self.normalized() == other.normalized()
    }
}

impl Eq for SemanticVersion {}

impl Hash for SemanticVersion {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.normalized().hash(state);
    }
}

impl Ord for SemanticVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.normalized().cmp(other.normalized())
    }
}

impl PartialOrd for SemanticVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for SemanticVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut components = self.components.iter();

        if let Some(first) = components.next() {
            write!(f, "{first}")?;
            for component in components {
                write!(f, ".{component}")?;
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Dependency {
    pub name: String,
    pub version: PackageVersion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: Option<usize>,
    pub message: String,
}

impl ParseError {
    pub(crate) fn at_line(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            message: message.into(),
        }
    }

    pub(crate) fn general(message: impl Into<String>) -> Self {
        Self {
            line: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {}: {}", line, self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for ParseError {}

impl PackageVersion {
    pub fn merge(self, other: Self) -> Result<Self, ()> {
        match (self, other) {
            (PackageVersion::Any, v) | (v, PackageVersion::Any) => Ok(v),

            (PackageVersion::Auto(a), PackageVersion::Auto(b)) => match a.merge(*b)? {
                PackageVersion::Exact(v) => Ok(PackageVersion::Exact(v)),
                inner => Ok(PackageVersion::Auto(Box::new(inner))),
            },
            (PackageVersion::Auto(a), other) | (other, PackageVersion::Auto(a)) => {
                match a.merge(other)? {
                    PackageVersion::Exact(v) => Ok(PackageVersion::Exact(v)),
                    inner => Ok(PackageVersion::Auto(Box::new(inner))),
                }
            }

            (PackageVersion::Exact(v1), PackageVersion::Exact(v2)) => {
                if v1 == v2 {
                    Ok(PackageVersion::Exact(v1))
                } else {
                    Err(())
                }
            }

            (PackageVersion::Exact(v), bounded @ PackageVersion::Bounded { .. })
            | (bounded @ PackageVersion::Bounded { .. }, PackageVersion::Exact(v)) => {
                if bounded.contains(&v) {
                    Ok(PackageVersion::Exact(v))
                } else {
                    Err(())
                }
            }

            (
                PackageVersion::Bounded {
                    lower_bound: l1,
                    upper_bound: u1,
                    excluded_versions: mut ex1,
                },
                PackageVersion::Bounded {
                    lower_bound: l2,
                    upper_bound: u2,
                    excluded_versions: ex2,
                },
            ) => {
                let lower_bound = intersect_lower(l1, l2);
                let upper_bound = intersect_upper(u1, u2);

                ex1.extend(ex2);
                ex1.sort();
                ex1.dedup();

                if let (Some((lo, lo_inc)), Some((hi, hi_inc))) = (&lower_bound, &upper_bound) {
                    match lo.cmp(hi) {
                        Ordering::Greater => return Err(()),
                        Ordering::Equal => {
                            if *lo_inc && *hi_inc && !ex1.contains(lo) {
                                return Ok(PackageVersion::Exact(lo.clone()));
                            } else {
                                return Err(());
                            }
                        }
                        Ordering::Less => {}
                    }
                }

                ex1.retain(|v| in_bounds(v, &lower_bound, &upper_bound));

                Ok(PackageVersion::Bounded {
                    lower_bound,
                    upper_bound,
                    excluded_versions: ex1,
                })
            }
        }
    }

    pub fn contains(&self, v: &SemanticVersion) -> bool {
        match self {
            PackageVersion::Auto(inner) => inner.contains(v),
            PackageVersion::Any => true,
            PackageVersion::Exact(exact) => exact == v,
            PackageVersion::Bounded {
                lower_bound,
                upper_bound,
                excluded_versions,
            } => in_bounds(v, lower_bound, upper_bound) && !excluded_versions.contains(v),
        }
    }
}

fn intersect_lower(
    a: Option<(SemanticVersion, bool)>,
    b: Option<(SemanticVersion, bool)>,
) -> Option<(SemanticVersion, bool)> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some((v1, inc1)), Some((v2, inc2))) => match v1.cmp(&v2) {
            Ordering::Greater => Some((v1, inc1)),
            Ordering::Less => Some((v2, inc2)),
            Ordering::Equal => Some((v1, inc1 && inc2)),
        },
    }
}

fn intersect_upper(
    a: Option<(SemanticVersion, bool)>,
    b: Option<(SemanticVersion, bool)>,
) -> Option<(SemanticVersion, bool)> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some((v1, inc1)), Some((v2, inc2))) => match v1.cmp(&v2) {
            Ordering::Less => Some((v1, inc1)),
            Ordering::Greater => Some((v2, inc2)),
            Ordering::Equal => Some((v1, inc1 && inc2)),
        },
    }
}

fn in_bounds(
    v: &SemanticVersion,
    lower: &Option<(SemanticVersion, bool)>,
    upper: &Option<(SemanticVersion, bool)>,
) -> bool {
    let above_lower = match lower {
        None => true,
        Some((lo, true)) => v >= lo,
        Some((lo, false)) => v > lo,
    };
    let below_upper = match upper {
        None => true,
        Some((hi, true)) => v <= hi,
        Some((hi, false)) => v < hi,
    };
    above_lower && below_upper
}

pub fn merge_dependencies(deps: Vec<Dependency>) -> Result<Vec<Dependency>, String> {
    let mut merged: Vec<Dependency> = Vec::with_capacity(deps.len());
    let mut indices: HashMap<String, usize> = HashMap::with_capacity(deps.len());

    for dep in deps {
        if let Some(&idx) = indices.get(&dep.name) {
            let existing = std::mem::replace(&mut merged[idx].version, PackageVersion::Any);
            match existing.clone().merge(dep.version.clone()) {
                Ok(combined) => merged[idx].version = combined,
                Err(()) => {
                    return Err(format!(
                        "Merge error on {}:\n\tExisting constraints: {:?}\n\tNew constraints: {:?}",
                        dep.name, existing, dep.version
                    )
                    .to_string());
                }
            }
        } else {
            indices.insert(dep.name.clone(), merged.len());
            merged.push(dep);
        }
    }

    Ok(merged)
}

// ---------------------------------------------------------------------------
// Public Entry Points
// ---------------------------------------------------------------------------

impl GraftFile {
    pub fn parse(input: impl AsRef<str>) -> Result<Self, ParseError> {
        parse_graft(input.as_ref())
    }
}

impl FromStr for GraftFile {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_graft(s)
    }
}

pub fn parse_graft(input: &str) -> Result<GraftFile, ParseError> {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Section {
        Metadata,
        Deps,
        MakeDeps,
        BootstrapDeps,
        Source,
        Prepare,
        Build,
        Install,
    }

    let mut current_section: Option<Section> = None;

    // @metadata accumulators
    let mut has_metadata = false;
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut website: Option<String> = None;
    let mut license: Option<String> = None;
    let mut version_builder = VersionSpecBuilder::default();
    let mut has_version_line = false;

    // @deps / @makedeps / @bootstrapdeps accumulators (preserve insertion order)
    let mut deps_map: Vec<(String, VersionSpecBuilder)> = Vec::new();
    let mut make_deps_map: Vec<(String, VersionSpecBuilder)> = Vec::new();
    let mut bootstrap_map: Vec<(Dependency, String, VersionSpecBuilder)> = Vec::new();

    // @source accumulators
    let mut sources: Vec<Source> = Vec::new();
    let mut current_source: Option<SourceBuilder> = None;

    // command accumulators
    let mut prep_cmds: Vec<String> = Vec::new();
    let mut build_cmds: Vec<String> = Vec::new();
    let mut install_cmds: Vec<String> = Vec::new();

    for (idx, raw_line) in input.lines().enumerate() {
        let line_num = idx + 1;
        let stripped = strip_comment(raw_line).trim();
        let in_command_section = matches!(
            current_section,
            Some(Section::Prepare | Section::Build | Section::Install)
        );
        let line = if in_command_section {
            raw_line.trim()
        } else {
            stripped
        };

        if line.is_empty() {
            continue;
        }

        if let Some(tag) = stripped.strip_prefix('@') {
            if let Some(src_builder) = current_source.take() {
                sources.push(src_builder.build()?);
            }

            let tag = tag.trim();
            current_section = Some(match tag {
                "metadata" => {
                    if has_metadata {
                        return Err(ParseError::at_line(
                            line_num,
                            "duplicate `@metadata` section",
                        ));
                    }
                    has_metadata = true;
                    Section::Metadata
                }
                "deps" => Section::Deps,
                "makedeps" => Section::MakeDeps,
                "bootstrapdeps" => Section::BootstrapDeps,
                "source" => {
                    current_source = Some(SourceBuilder::new(line_num));
                    Section::Source
                }
                "prepare" => Section::Prepare,
                "build" => Section::Build,
                "install" => Section::Install,
                _ => {
                    return Err(ParseError::at_line(
                        line_num,
                        format!("unknown section `@{}`", tag),
                    ));
                }
            });
            continue;
        }

        if in_command_section && stripped.is_empty() && !matches!(line, ";;" | ";&" | ";;&") {
            continue;
        }

        let section = current_section.ok_or_else(|| {
            ParseError::at_line(line_num, "content encountered before any `@section` header")
        })?;

        match section {
            Section::Metadata => {
                let (key, val) = split_kv(line, line_num)?;
                match key {
                    "name" => {
                        if name.is_some() {
                            return Err(ParseError::at_line(line_num, "duplicate `name` field"));
                        }
                        if val.is_empty() {
                            return Err(ParseError::at_line(line_num, "`name` cannot be empty"));
                        }
                        name = Some(val.to_string());
                    }
                    "description" => {
                        if description.is_some() {
                            return Err(ParseError::at_line(
                                line_num,
                                "duplicate `description` field",
                            ));
                        }
                        description = Some(val.to_string());
                    }
                    "website" => {
                        if website.is_some() {
                            return Err(ParseError::at_line(line_num, "duplicate `website` field"));
                        }
                        website = Some(val.to_string());
                    }
                    "license" | "licence" => {
                        if license.is_some() {
                            return Err(ParseError::at_line(line_num, "duplicate `license` field"));
                        }
                        license = Some(val.to_string());
                    }
                    "version" => {
                        has_version_line = true;
                        version_builder
                            .add_spec_list(val, true)
                            .map_err(|e| ParseError::at_line(line_num, e))?;
                    }
                    _ => {
                        return Err(ParseError::at_line(
                            line_num,
                            format!("unknown metadata key `{}`", key),
                        ));
                    }
                }
            }
            Section::Deps => {
                add_dependency_line(&mut deps_map, line, line_num)?;
            }
            Section::MakeDeps => {
                add_dependency_line(&mut make_deps_map, line, line_num)?;
            }
            Section::BootstrapDeps => {
                add_bootstrap_line(&mut bootstrap_map, line, line_num)?;
            }
            Section::Source => {
                let src = current_source
                    .as_mut()
                    .expect("current_source initialized on @source");
                let (key, val) = split_kv(line, line_num)?;
                src.apply_field(key, val, line_num)?;
            }
            Section::Prepare => prep_cmds.push(line.to_string()),
            Section::Build => build_cmds.push(line.to_string()),
            Section::Install => install_cmds.push(line.to_string()),
        }
    }

    if let Some(src_builder) = current_source.take() {
        sources.push(src_builder.build()?);
    }

    if !has_metadata {
        return Err(ParseError::general("missing required `@metadata` section"));
    }

    let pkg_name =
        name.ok_or_else(|| ParseError::general("missing required `name` field in `@metadata`"))?;

    if !has_version_line {
        return Err(ParseError::general(
            "missing required `version` field in `@metadata`",
        ));
    }

    let pkg_version = version_builder
        .build()
        .map_err(|e| ParseError::general(format!("invalid package version: {}", e)))?;

    let deps = finalize_dependencies(deps_map)?;
    let make_deps = finalize_dependencies(make_deps_map)?;

    let mut bootstrap_deps = HashMap::with_capacity(bootstrap_map.len());
    for (target_dep, boot_name, boot_builder) in bootstrap_map {
        let boot_version = boot_builder.build().map_err(|e| {
            ParseError::general(format!(
                "invalid version constraint for bootstrap dependency `{}`: {}",
                boot_name, e
            ))
        })?;
        bootstrap_deps.insert(
            target_dep,
            Dependency {
                name: boot_name,
                version: boot_version,
            },
        );
    }

    Ok(GraftFile {
        metadata: PackageMetadata {
            name: pkg_name,
            description,
            website,
            license,
            version: pkg_version,
        },
        deps,
        make_deps,
        bootstrap_deps,
        sources,
        prep_cmds,
        build_cmds,
        install_cmds,
    })
}

// ---------------------------------------------------------------------------
// Internal Helpers
// ---------------------------------------------------------------------------

/// Strips unquoted `;` inline comments while preserving apostrophes (e.g. `it's`),
/// double-quoted strings (`"a;b"`), and escaped semicolons (`\;`).
fn strip_comment(line: &str) -> &str {
    let mut in_double_quotes = false;
    let mut escaped = false;

    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => in_double_quotes = !in_double_quotes,
            ';' if !in_double_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn split_kv(line: &str, line_num: usize) -> Result<(&str, &str), ParseError> {
    let (k, v) = line.split_once(':').ok_or_else(|| {
        ParseError::at_line(line_num, format!("expected `key: value`, got `{}`", line))
    })?;
    Ok((k.trim(), v.trim()))
}

// ---------------------------------------------------------------------------
// Dependency & Version Parsing
// ---------------------------------------------------------------------------

fn add_dependency_line(
    list: &mut Vec<(String, VersionSpecBuilder)>,
    line: &str,
    line_num: usize,
) -> Result<(), ParseError> {
    let (dep_name, constraint_opt) = split_dep_spec(line, line_num)?;

    let builder = match list.iter_mut().find(|(n, _)| n == dep_name) {
        Some((_, b)) => b,
        None => {
            list.push((dep_name.to_string(), VersionSpecBuilder::default()));
            &mut list.last_mut().unwrap().1
        }
    };

    if let Some(constraint) = constraint_opt {
        builder
            .add_spec_list(constraint, false)
            .map_err(|e| ParseError::at_line(line_num, e))?;
    }

    Ok(())
}

fn add_bootstrap_line(
    list: &mut Vec<(Dependency, String, VersionSpecBuilder)>,
    line: &str,
    line_num: usize,
) -> Result<(), ParseError> {
    let rest = line.strip_prefix('[').ok_or_else(|| {
        ParseError::at_line(
            line_num,
            "bootstrap dependency must start with `[target_package]`",
        )
    })?;

    let (target_raw, boot_raw) = rest
        .split_once(']')
        .ok_or_else(|| ParseError::at_line(line_num, "unclosed `[` in bootstrap dependency"))?;

    let target_dep = parse_single_dependency(target_raw.trim(), line_num)?;
    let (boot_name, boot_constraint) = split_dep_spec(boot_raw.trim(), line_num)?;

    let builder = match list.iter_mut().find(|(k, _, _)| k == &target_dep) {
        Some((_, existing_boot_name, b)) => {
            if existing_boot_name != boot_name {
                return Err(ParseError::at_line(
                    line_num,
                    format!(
                        "conflicting bootstrap dependencies `{}` and `{}` for `{}`",
                        existing_boot_name, boot_name, target_dep.name
                    ),
                ));
            }
            b
        }
        None => {
            list.push((
                target_dep,
                boot_name.to_string(),
                VersionSpecBuilder::default(),
            ));
            &mut list.last_mut().unwrap().2
        }
    };

    if let Some(constraint) = boot_constraint {
        builder
            .add_spec_list(constraint, false)
            .map_err(|e| ParseError::at_line(line_num, e))?;
    }

    Ok(())
}

pub(crate) fn parse_single_dependency(
    spec: &str,
    line_num: usize,
) -> Result<Dependency, ParseError> {
    let (name, constraint_opt) = split_dep_spec(spec, line_num)?;
    let mut builder = VersionSpecBuilder::default();
    if let Some(constraint) = constraint_opt {
        builder
            .add_spec_list(constraint, false)
            .map_err(|e| ParseError::at_line(line_num, e))?;
    }
    let version = builder
        .build()
        .map_err(|e| ParseError::at_line(line_num, e))?;
    Ok(Dependency {
        name: name.to_string(),
        version,
    })
}

/// Splits `<package_name> [version_constraint]` into `(name, Some(constraint))` or `(name, None)`.
fn split_dep_spec(spec: &str, line_num: usize) -> Result<(&str, Option<&str>), ParseError> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Err(ParseError::at_line(
            line_num,
            "empty dependency specification",
        ));
    }

    // Look for the first version comparison operator (`>=`, `<=`, `!=`, `==`, `>`, `<`, `=`).
    if let Some(op_idx) = find_first_operator(spec) {
        let name = spec[..op_idx].trim();
        let constraint = spec[op_idx..].trim();
        if name.is_empty() {
            return Err(ParseError::at_line(
                line_num,
                format!("missing dependency name before `{}`", constraint),
            ));
        }
        return Ok((name, Some(constraint)));
    }

    // Check for bare exact version after whitespace (e.g., `foo 1.2.3`).
    if let Some((prefix, last_tok)) = spec.rsplit_once(char::is_whitespace) {
        let prefix = prefix.trim();
        if !prefix.is_empty() && parse_semver(last_tok).is_ok() {
            return Ok((prefix, Some(last_tok)));
        }
    }

    Ok((spec, None))
}

fn find_first_operator(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'>' | b'<' | b'=' => return Some(i),
            b'!' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

fn finalize_dependencies(
    list: Vec<(String, VersionSpecBuilder)>,
) -> Result<Vec<Dependency>, ParseError> {
    let mut out = Vec::with_capacity(list.len());
    for (name, builder) in list {
        let version = builder.build().map_err(|e| {
            ParseError::general(format!(
                "invalid version constraint for dependency `{}`: {}",
                name, e
            ))
        })?;
        out.push(Dependency { name, version });
    }
    match merge_dependencies(out) {
        Ok(deps) => Ok(deps),
        Err(s) => Err(ParseError::general(s)),
    }
}

#[derive(Default)]
struct VersionSpecBuilder {
    is_auto: bool,
    exact: Option<SemanticVersion>,
    lower_bound: Option<(SemanticVersion, bool)>,
    upper_bound: Option<(SemanticVersion, bool)>,
    excluded_versions: Vec<SemanticVersion>,
}

impl VersionSpecBuilder {
    fn add_spec_list(&mut self, raw: &str, allow_auto: bool) -> Result<(), String> {
        for part in raw.split(',') {
            let part = part.trim();
            if part.is_empty() {
                return Err("empty version constraint".to_string());
            }
            self.add_single_spec(part, allow_auto)?;
        }
        Ok(())
    }

    fn add_single_spec(&mut self, mut s: &str, allow_auto: bool) -> Result<(), String> {
        // Check for leading `auto` keyword
        if let Some(rest) = strip_keyword(s, "auto") {
            if !allow_auto {
                return Err("`auto` version qualifier is only allowed in `@metadata`".to_string());
            }
            if self.exact.is_some() {
                return Err("`auto` cannot be combined with an exact version".to_string());
            }
            self.is_auto = true;
            s = rest.trim();
            if s.is_empty() {
                return Ok(());
            }
        }

        if s == "*" || s.eq_ignore_ascii_case("any") {
            return Ok(());
        }

        #[derive(Clone, Copy)]
        enum Op {
            Ge,
            Gt,
            Le,
            Lt,
            Ne,
            Eq,
        }

        let (op, ver_str) = if let Some(rest) = s.strip_prefix(">=") {
            (Op::Ge, rest.trim())
        } else if let Some(rest) = s.strip_prefix("<=") {
            (Op::Le, rest.trim())
        } else if let Some(rest) = s.strip_prefix("!=") {
            (Op::Ne, rest.trim())
        } else if let Some(rest) = s.strip_prefix("==") {
            (Op::Eq, rest.trim())
        } else if let Some(rest) = s.strip_prefix('>') {
            (Op::Gt, rest.trim())
        } else if let Some(rest) = s.strip_prefix('<') {
            (Op::Lt, rest.trim())
        } else if let Some(rest) = s.strip_prefix('=') {
            (Op::Eq, rest.trim())
        } else {
            (Op::Eq, s)
        };

        let ver = parse_semver(ver_str)?;

        match op {
            Op::Eq => {
                if self.is_auto
                    || self.lower_bound.is_some()
                    || self.upper_bound.is_some()
                    || !self.excluded_versions.is_empty()
                {
                    return Err(
                        "exact version cannot be combined with bounds, exclusions, or `auto`"
                            .to_string(),
                    );
                }
                if let Some(existing) = &self.exact {
                    if existing != &ver {
                        return Err("conflicting exact versions".to_string());
                    }
                }
                self.exact = Some(ver);
            }
            Op::Ge | Op::Gt => {
                if self.exact.is_some() {
                    return Err("cannot combine lower bound with an exact version".to_string());
                }
                let inclusive = matches!(op, Op::Ge);
                match &self.lower_bound {
                    None => self.lower_bound = Some((ver, inclusive)),
                    Some((prev_v, prev_inc)) => {
                        if &ver > prev_v {
                            self.lower_bound = Some((ver, inclusive));
                        } else if &ver == prev_v {
                            self.lower_bound = Some((ver, *prev_inc && inclusive));
                        }
                    }
                }
            }
            Op::Le | Op::Lt => {
                if self.exact.is_some() {
                    return Err("cannot combine upper bound with an exact version".to_string());
                }
                let inclusive = matches!(op, Op::Le);
                match &self.upper_bound {
                    None => self.upper_bound = Some((ver, inclusive)),
                    Some((prev_v, prev_inc)) => {
                        if &ver < prev_v {
                            self.upper_bound = Some((ver, inclusive));
                        } else if &ver == prev_v {
                            self.upper_bound = Some((ver, *prev_inc && inclusive));
                        }
                    }
                }
            }
            Op::Ne => {
                if self.exact.is_some() {
                    return Err("cannot combine `!=` exclusion with an exact version".to_string());
                }
                if !self.excluded_versions.contains(&ver) {
                    self.excluded_versions.push(ver);
                }
            }
        }

        Ok(())
    }

    fn build(self) -> Result<PackageVersion, String> {
        if let (Some((lo, lo_inc)), Some((hi, hi_inc))) = (&self.lower_bound, &self.upper_bound) {
            if lo > hi || (lo == hi && !(*lo_inc && *hi_inc)) {
                return Err("lower version bound exceeds upper version bound".to_string());
            }
        }

        if let Some(ver) = self.exact {
            return Ok(PackageVersion::Exact(ver));
        }

        let has_bounds = self.lower_bound.is_some()
            || self.upper_bound.is_some()
            || !self.excluded_versions.is_empty();

        let inner = if has_bounds {
            PackageVersion::Bounded {
                lower_bound: self.lower_bound,
                upper_bound: self.upper_bound,
                excluded_versions: self.excluded_versions,
            }
        } else {
            PackageVersion::Any
        };

        if self.is_auto {
            Ok(PackageVersion::Auto(Box::new(inner)))
        } else {
            Ok(inner)
        }
    }
}

fn strip_keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest)
    } else {
        None
    }
}

fn parse_semver(s: &str) -> Result<SemanticVersion, String> {
    if s.is_empty() {
        return Err("expected semantic version, got empty string".to_string());
    }
    let mut components = Vec::new();
    for part in s.split('.') {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("invalid semantic version `{}`", s));
        }
        let num = part
            .parse::<usize>()
            .map_err(|_| format!("version component overflow in `{}`", s))?;
        components.push(num);
    }
    Ok(SemanticVersion::new(components))
}

// ---------------------------------------------------------------------------
// Source & Checksum Parsing
// ---------------------------------------------------------------------------

struct SourceBuilder {
    start_line: usize,
    index_url: Option<SourceUri>,
    index_match: Vec<String>,
    source_url: Option<SourceUri>,
    source_match: Option<String>,
    gpg: Option<String>,
    raw_hash: Option<(String, usize)>,
    hash_algorithm: Option<(HashAlgorithm, usize)>,
    hash_url: Option<String>,
    hash_match: Option<String>,
}

impl SourceBuilder {
    fn new(start_line: usize) -> Self {
        Self {
            start_line,
            index_url: None,
            index_match: Vec::new(),
            source_url: None,
            source_match: None,
            gpg: None,
            raw_hash: None,
            hash_algorithm: None,
            hash_url: None,
            hash_match: None
        }
    }

    fn apply_field(&mut self, key: &str, val: &str, line_num: usize) -> Result<(), ParseError> {
        match key {
            "index_url" => {
                if self.index_url.is_some() {
                    return Err(ParseError::at_line(line_num, "duplicate `index_url` field"));
                }
                self.index_url = Some(parse_source_uri(val, line_num)?);
            }
            "index_match" => {
                if val.is_empty() {
                    return Err(ParseError::at_line(
                        line_num,
                        "`index_match` cannot be empty",
                    ));
                }
                self.index_match.push(val.to_string());
            }
            "source_url" => {
                if self.source_url.is_some() {
                    return Err(ParseError::at_line(
                        line_num,
                        "duplicate `source_url` field",
                    ));
                }
                self.source_url = Some(parse_source_uri(val, line_num)?);
            }
            "source_match" => {
                if self.source_match.is_some() {
                    return Err(ParseError::at_line(
                        line_num,
                        "duplicate `source_match` field",
                    ));
                }
                if val.is_empty() {
                    return Err(ParseError::at_line(
                        line_num,
                        "`source_match` cannot be empty",
                    ));
                }
                self.source_match = Some(val.to_string());
            }
            "gpg" => {
                if self.gpg.is_some() {
                    return Err(ParseError::at_line(line_num, "duplicate `gpg` field"));
                }
                if val.is_empty() {
                    return Err(ParseError::at_line(line_num, "`gpg` cannot be empty"));
                }
                self.gpg = Some(val.to_string());
            }
            "hash" => {
                if self.raw_hash.is_some() {
                    return Err(ParseError::at_line(line_num, "duplicate `hash` field"));
                }
                if val.is_empty() {
                    return Err(ParseError::at_line(line_num, "`hash` cannot be empty"));
                }
                self.raw_hash = Some((val.to_string(), line_num));
            }
            "hash_algorithm" => {
                if self.hash_algorithm.is_some() {
                    return Err(ParseError::at_line(
                        line_num,
                        "duplicate `hash_algorithm` field",
                    ));
                }
                let algo = parse_hash_algorithm(val, line_num)?;
                self.hash_algorithm = Some((algo, line_num));
            }
            "hash_url" => {
                if self.hash_url.is_some() {
                    return Err(ParseError::at_line(line_num, "duplicate `hash_url` field"));
                }
                if val.is_empty() {
                    return Err(ParseError::at_line(line_num, "`hash_url` cannot be empty"));
                }
                self.hash_url = Some(val.to_string());
            }
            "hash_match" => {
                if self.hash_match.is_some() {
                    return Err(ParseError::at_line(line_num, "duplicate `hash_match` field"));
                }
                if val.is_empty() {
                    return Err(ParseError::at_line(line_num, "`hash_match` cannot be empty"));
                }
                self.hash_match = Some(val.to_string());
            }
            _ => {
                return Err(ParseError::at_line(
                    line_num,
                    format!("unknown `@source` key `{}`", key),
                ));
            }
        }
        Ok(())
    }

    fn build(self) -> Result<Source, ParseError> {
        let source_url = self.source_url.ok_or_else(|| {
            ParseError::at_line(
                self.start_line,
                "`@source` block is missing required `source_url` field",
            )
        })?;

        let hash = match (self.raw_hash, self.hash_algorithm) {
            (None, None) => None,
            (None, Some((_, algo_line))) => {
                return Err(ParseError::at_line(
                    algo_line,
                    "`hash_algorithm` specified without a `hash` field",
                ));
            }
            (Some((raw, _)), algo_opt) if raw.eq_ignore_ascii_case("auto") => {
                Some(Checksum::Auto {
                    algorithm: algo_opt.map(|(a, _)| a),
                })
            }
            (Some((raw, hash_line)), algo_opt) => {
                // Support both `hash: <hex>` and `hash: <algo>:<hex>`
                let (inline_algo, hex_val) = if let Some((prefix, rest)) = raw.split_once(':') {
                    let parsed = parse_hash_algorithm(prefix.trim(), hash_line)?;
                    (Some(parsed), rest.trim())
                } else {
                    (None, raw.as_str())
                };

                let algorithm = match (inline_algo, algo_opt) {
                    (Some(a1), Some((a2, algo_line))) if a1 != a2 => {
                        return Err(ParseError::at_line(
                            algo_line,
                            "conflicting hash algorithms between `hash` and `hash_algorithm`",
                        ));
                    }
                    (Some(a), _) => a,
                    (None, Some((a, _))) => a,
                    (None, None) => HashAlgorithm::default(),
                };

                if hex_val.is_empty() || !hex_val.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(ParseError::at_line(
                        hash_line,
                        format!("invalid hexadecimal checksum `{}`", hex_val),
                    ));
                }

                Some(Checksum::Explicit {
                    algorithm,
                    value: hex_val.to_string(),
                })
            }
        };

        if (self.hash_url.is_some() || self.hash_match.is_some())
            && !matches!(&hash, Some(Checksum::Auto { .. }))
        {
            return Err(ParseError::at_line(
                self.start_line,
                "`hash_url`/`hash_match` require `hash: auto`",
            ));
        }

        Ok(Source {
            index_url: self.index_url,
            index_match: self.index_match,
            source_url,
            source_match: self.source_match,
            gpg: self.gpg,
            hash,
            hash_url: self.hash_url,
            hash_match: self.hash_match
        })
    }
}

fn parse_hash_algorithm(s: &str, line_num: usize) -> Result<HashAlgorithm, ParseError> {
    match s.to_ascii_lowercase().as_str() {
        "sha256" | "sha-256" => Ok(HashAlgorithm::Sha256),
        "sha512" | "sha-512" => Ok(HashAlgorithm::Sha512),
        "blake3" | "b3" => Ok(HashAlgorithm::Blake3),
        _ => Err(ParseError::at_line(
            line_num,
            format!("unsupported hash algorithm `{}`", s),
        )),
    }
}

fn parse_source_uri(raw: &str, line_num: usize) -> Result<SourceUri, ParseError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(ParseError::at_line(line_num, "URI cannot be empty"));
    }

    let (scheme, remainder) = if let Some(rest) = raw.strip_prefix("git+") {
        if !(rest.starts_with("http://")
            || rest.starts_with("https://")
            || rest.starts_with("ssh://")
            || rest.starts_with("git://"))
        {
            return Err(ParseError::at_line(
                line_num,
                format!("unsupported git transport in `{}`", raw),
            ));
        }
        (SourceScheme::Git, rest)
    } else if let Some(rest) = raw.strip_prefix("file+") {
        if !(rest.starts_with("http://") || rest.starts_with("https://")) {
            return Err(ParseError::at_line(
                line_num,
                format!(
                    "`file+` URI must wrap `http://` or `https://`, got `{}`",
                    raw
                ),
            ));
        }
        (SourceScheme::File, rest)
    } else if raw.starts_with("http://") || raw.starts_with("https://") {
        (SourceScheme::Http, raw)
    } else if let Some(rest) = raw.strip_prefix("local://") {
        if rest.is_empty() {
            return Err(ParseError::at_line(line_num, "empty `local://` path"));
        }
        (SourceScheme::Local, rest)
    } else if !raw.contains("://") {
        (SourceScheme::Local, raw)
    } else {
        return Err(ParseError::at_line(
            line_num,
            format!("unsupported URI scheme in `{}`", raw),
        ));
    };

    if scheme == SourceScheme::Git {
        if let Some((base_url, fragment)) = remainder.split_once('#') {
            if base_url.is_empty() {
                return Err(ParseError::at_line(
                    line_num,
                    "missing repository URL before `#`",
                ));
            }
            let git_ref = if let Some(tag) = fragment.strip_prefix("tag=") {
                if tag.is_empty() {
                    return Err(ParseError::at_line(line_num, "empty `#tag=` reference"));
                }
                GitRef::Tag(tag.to_string())
            } else if let Some(branch) = fragment.strip_prefix("branch=") {
                if branch.is_empty() {
                    return Err(ParseError::at_line(line_num, "empty `#branch=` reference"));
                }
                GitRef::Branch(branch.to_string())
            } else if let Some(commit) = fragment
                .strip_prefix("commit=")
                .or_else(|| fragment.strip_prefix("rev="))
            {
                if commit.is_empty() {
                    return Err(ParseError::at_line(line_num, "empty `#commit=` reference"));
                }
                GitRef::Commit(commit.to_string())
            } else {
                return Err(ParseError::at_line(
                    line_num,
                    format!(
                        "invalid git ref fragment `#{}` (expected `#tag=`, `#branch=`, or `#commit=`)",
                        fragment
                    ),
                ));
            };

            return Ok(SourceUri {
                scheme,
                url: base_url.to_string(),
                git_ref: Some(git_ref),
            });
        }
    }

    Ok(SourceUri {
        scheme,
        url: remainder.to_string(),
        git_ref: None,
    })
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_example_1() {
        let input = r#"
@metadata ; inline comment - @ tagged sections don't have to be in this order
name: example package that can have spaces in the name
description : it's my cool little package ; spaces around the colon are ignored
version : auto < 4.0 ; goes upstream to find the newest version matching all constraints
version : != 3.14.15 ; excludes specific bugged versions
version : auto >= 3.0 ; metadata lines aren't ordered
website: https://package.dev/this_cool_thing
license: GPL-2.0-only

@deps
package2 >= 2.0
package1 ; no qualifiers means Any
package2 < 4.0
package2 != 2.3

@makedeps
compiler > 1.0
autoconf
automake
pkgconf

@bootstrapdeps
[package2]bootstrap_p2 < 4.0
[package2]bootstrap_p2 >= 2.0
[package2]bootstrap_p2 != 2.3

@source
index_url: git+https://git.savannah.gnu.org/git/example.git
index_match: release-{1}_{2}_{3}
source_url: https://mirror.example.org/releases/example-{1}.{2}.{3}.tar.gz
hash: auto ; resolved and pinned into .graft.lock
hash_algorithm: sha512 ; optional, defaults to sha256

@prepare
autoreconf -fi

@build
./configure --prefix=/usr --enable-unicode --enable-affinity
make -j"$(nproc)"

@install
make DESTDIR="$GRAFT_DEST" install
"#;

        let graft: GraftFile = input.parse().expect("example 1 should parse");

        assert_eq!(
            graft.metadata.name,
            "example package that can have spaces in the name"
        );
        assert_eq!(
            graft.metadata.description.as_deref(),
            Some("it's my cool little package")
        );
        assert_eq!(
            graft.metadata.website.as_deref(),
            Some("https://package.dev/this_cool_thing")
        );
        assert_eq!(graft.metadata.license.as_deref(), Some("GPL-2.0-only"));
        assert_eq!(
            graft.metadata.version,
            PackageVersion::Auto(Box::new(PackageVersion::Bounded {
                lower_bound: Some((SemanticVersion::new(vec![3, 0]), true)),
                upper_bound: Some((SemanticVersion::new(vec![4, 0]), false)),
                excluded_versions: vec![SemanticVersion::new(vec![3, 14, 15])],
            }))
        );

        assert_eq!(
            graft.deps,
            vec![
                Dependency {
                    name: "package2".to_string(),
                    version: PackageVersion::Bounded {
                        lower_bound: Some((SemanticVersion::new(vec![2, 0]), true)),
                        upper_bound: Some((SemanticVersion::new(vec![4, 0]), false)),
                        excluded_versions: vec![SemanticVersion::new(vec![2, 3])],
                    },
                },
                Dependency {
                    name: "package1".to_string(),
                    version: PackageVersion::Any,
                },
            ]
        );

        assert_eq!(
            graft.make_deps,
            vec![
                Dependency {
                    name: "compiler".to_string(),
                    version: PackageVersion::Bounded {
                        lower_bound: Some((SemanticVersion::new(vec![1, 0]), false)),
                        upper_bound: None,
                        excluded_versions: vec![],
                    },
                },
                Dependency {
                    name: "autoconf".to_string(),
                    version: PackageVersion::Any,
                },
                Dependency {
                    name: "automake".to_string(),
                    version: PackageVersion::Any,
                },
                Dependency {
                    name: "pkgconf".to_string(),
                    version: PackageVersion::Any,
                },
            ]
        );

        let expected_key = Dependency {
            name: "package2".to_string(),
            version: PackageVersion::Any,
        };
        let expected_val = Dependency {
            name: "bootstrap_p2".to_string(),
            version: PackageVersion::Bounded {
                lower_bound: Some((SemanticVersion::new(vec![2, 0]), true)),
                upper_bound: Some((SemanticVersion::new(vec![4, 0]), false)),
                excluded_versions: vec![SemanticVersion::new(vec![2, 3])],
            },
        };
        assert_eq!(graft.bootstrap_deps.len(), 1);
        assert_eq!(graft.bootstrap_deps.get(&expected_key), Some(&expected_val));

        assert_eq!(
            graft.sources,
            vec![Source {
                index_url: Some(SourceUri {
                    scheme: SourceScheme::Git,
                    url: "https://git.savannah.gnu.org/git/example.git".to_string(),
                    git_ref: None,
                }),
                index_match: vec!["release-{1}_{2}_{3}".to_string()],
                source_url: SourceUri {
                    scheme: SourceScheme::Http,
                    url: "https://mirror.example.org/releases/example-{1}.{2}.{3}.tar.gz"
                        .to_string(),
                    git_ref: None,
                },
                source_match: None,
                gpg: None,
                hash: Some(Checksum::Auto {
                    algorithm: Some(HashAlgorithm::Sha512),
                }),
                
                hash_url: None,
                hash_match: None
            }]
        );

        assert_eq!(graft.prep_cmds, vec!["autoreconf -fi"]);
        assert_eq!(
            graft.build_cmds,
            vec![
                "./configure --prefix=/usr --enable-unicode --enable-affinity",
                "make -j\"$(nproc)\"",
            ]
        );
        assert_eq!(
            graft.install_cmds,
            vec!["make DESTDIR=\"$GRAFT_DEST\" install"]
        );
    }

    #[test]
    fn test_command_sections_preserve_shell_semicolons() {
        let input = r#"
@metadata ; inline comments still work in metadata
name: shell-syntax
version: 1.0.0

@prepare
if [ -x /bin/sh ]; then
  echo yes
fi
case $(uname -m) in
  x86_64)
    echo 64
    ;;
esac
echo 'a;b'

@build
make -j"$(nproc)"

@install
install -Dm755 app "$GRAFT_DEST/usr/bin/app"
"#;

        let graft = GraftFile::parse(input).expect("shell syntax should parse");
        assert_eq!(graft.metadata.name, "shell-syntax");
        assert_eq!(
            graft.prep_cmds,
            vec![
                "if [ -x /bin/sh ]; then",
                "echo yes",
                "fi",
                "case $(uname -m) in",
                "x86_64)",
                "echo 64",
                ";;",
                "esac",
                "echo 'a;b'",
            ]
        );
        assert_eq!(graft.build_cmds, vec!["make -j\"$(nproc)\""]);
        assert_eq!(
            graft.install_cmds,
            vec!["install -Dm755 app \"$GRAFT_DEST/usr/bin/app\""]
        );
    }

    #[test]
    fn test_example_2() {
        let input = r#"
@metadata
name: hello
description: GNU greeting utility
version: auto >= 2.10
version: auto < 3.0
website: https://www.gnu.org/software/hello/
license: GPL-3.0-or-later

@source
index_url: https://ftp.gnu.org/gnu/hello/
index_match: hello-{1}.{2}.tar.gz
index_match: hello-{1}.{2}.{3}.tar.gz
source_url: https://ftp.gnu.org/gnu/hello/hello-{1}.{2}.tar.gz
gpg: 325F650C4C2B6AD58807327A3602B07F55D0C732
hash: auto ; uses default sha256

@build
./configure --prefix=/usr
make -j"$(nproc)"

@install
make DESTDIR="$GRAFT_DEST" install
"#;

        let graft = GraftFile::parse(input).expect("example 2 should parse");
        assert_eq!(graft.metadata.name, "hello");
        assert_eq!(
            graft.metadata.version,
            PackageVersion::Auto(Box::new(PackageVersion::Bounded {
                lower_bound: Some((SemanticVersion::new(vec![2, 10]), true)),
                upper_bound: Some((SemanticVersion::new(vec![3, 0]), false)),
                excluded_versions: vec![],
            }))
        );
        assert_eq!(
            graft.sources,
            vec![Source {
                index_url: Some(SourceUri {
                    scheme: SourceScheme::Http,
                    url: "https://ftp.gnu.org/gnu/hello/".to_string(),
                    git_ref: None,
                }),
                index_match: vec![
                    "hello-{1}.{2}.tar.gz".to_string(),
                    "hello-{1}.{2}.{3}.tar.gz".to_string(),
                ],
                source_url: SourceUri {
                    scheme: SourceScheme::Http,
                    url: "https://ftp.gnu.org/gnu/hello/hello-{1}.{2}.tar.gz".to_string(),
                    git_ref: None,
                },
                source_match: None,
                gpg: Some("325F650C4C2B6AD58807327A3602B07F55D0C732".to_string()),
                hash: Some(Checksum::Auto { algorithm: None }),

                hash_url: None,
                hash_match: None
            }]
        );
    }

    #[test]
    fn test_example_3() {
        let input = r#"
@metadata
name: cool-tool
description: A terminal utility built straight from Git tags
version: auto >= 1.0
license: MIT

@makedeps
cargo >= 1.80

@source
index_match: v{1}.{2}.{3}
source_url: git+https://codeberg.org/dev/cool-tool.git#tag=v{1}.{2}.{3}

@build
cargo build --release --locked

@install
install -Dm755 target/release/cool-tool "$GRAFT_DEST/usr/bin/cool-tool"
"#;

        let graft = GraftFile::parse(input).expect("example 3 should parse");
        assert_eq!(graft.metadata.name, "cool-tool");
        assert_eq!(
            graft.sources,
            vec![Source {
                index_url: None,
                index_match: vec!["v{1}.{2}.{3}".to_string()],
                source_url: SourceUri {
                    scheme: SourceScheme::Git,
                    url: "https://codeberg.org/dev/cool-tool.git".to_string(),
                    git_ref: Some(GitRef::Tag("v{1}.{2}.{3}".to_string())),
                },
                source_match: None,
                gpg: None,
                hash: None,

                hash_url: None,
                hash_match: None
            }]
        );
    }

    #[test]
    fn test_example_4() {
        let input = r#"
@metadata
name: legacy-lib
description: Pinned C library with an out-of-tree compiler fix
version: 1.2.4
license: BSD-3-Clause

@source
source_url: https://downloads.example.org/legacy-lib/v{1}.{2}/
source_match: legacy-lib-{1}.{2}.{3}-src-*.tar.xz
hash: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855

@source
source_url: file+https://patches.example.org/legacy-lib/fix-gcc15.patch
hash: 8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4

@prepare
patch -Np1 -i ../fix-gcc15.patch

@build
make PREFIX=/usr -j"$(nproc)"

@install
make PREFIX=/usr DESTDIR="$GRAFT_DEST" install
"#;

        let graft = GraftFile::parse(input).expect("example 4 should parse");
        assert_eq!(
            graft.metadata.version,
            PackageVersion::Exact(SemanticVersion::new(vec![1, 2, 4]))
        );
        assert_eq!(
            graft.sources,
            vec![
                Source {
                    index_url: None,
                    index_match: vec![],
                    source_url: SourceUri {
                        scheme: SourceScheme::Http,
                        url: "https://downloads.example.org/legacy-lib/v{1}.{2}/".to_string(),
                        git_ref: None,
                    },
                    source_match: Some("legacy-lib-{1}.{2}.{3}-src-*.tar.xz".to_string()),
                    gpg: None,
                    hash: Some(Checksum::Explicit {
                        algorithm: HashAlgorithm::Sha256,
                        value: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                            .to_string(),
                    }),

                    hash_url: None,
                    hash_match: None
                },
                Source {
                    index_url: None,
                    index_match: vec![],
                    source_url: SourceUri {
                        scheme: SourceScheme::File,
                        url: "https://patches.example.org/legacy-lib/fix-gcc15.patch".to_string(),
                        git_ref: None,
                    },
                    source_match: None,
                    gpg: None,
                    hash: Some(Checksum::Explicit {
                        algorithm: HashAlgorithm::Sha256,
                        value: "8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4"
                            .to_string(),
                    }),

                    hash_url: None,
                    hash_match: None
                },
            ]
        );
    }

    #[test]
    fn test_british_licence_spelling_and_unordered_sections() {
        let input = r#"
@build
make

@metadata
name: british-pkg
version: auto
licence: Apache-2.0
"#;
        let graft =
            GraftFile::parse(input).expect("should accept `licence` and unordered sections");
        assert_eq!(graft.metadata.license.as_deref(), Some("Apache-2.0"));
        assert_eq!(
            graft.metadata.version,
            PackageVersion::Auto(Box::new(PackageVersion::Any))
        );
        assert_eq!(graft.build_cmds, vec!["make"]);
    }
}
