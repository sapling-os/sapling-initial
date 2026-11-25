use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use crate::pkg_fetch::VersionProvider;
use crate::scion::{GitRef, SemanticVersion, Source, SourceScheme, SourceUri};
use crate::ui;

#[derive(Default)]
pub struct NetworkVersionProvider {
    cache: BTreeMap<String, Vec<SemanticVersion>>,
}

impl NetworkVersionProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

impl VersionProvider for NetworkVersionProvider {
    fn available_versions(
        &mut self,
        package: &str,
        sources: &[Source],
    ) -> Result<Vec<SemanticVersion>, String> {
        if let Some(cached) = self.cache.get(package) {
            ui::detail(format!("Using cached version list for '{package}'"));
            return Ok(cached.clone());
        }

        ui::detail(format!("Resolving versions for '{package}'"));

        let mut found = BTreeSet::new();
        let mut errors = Vec::new();
        let mut attempted = false;

        for source in sources {
            match versions_from_source(source) {
                Ok(Some(versions)) => {
                    attempted = true;
                    found.extend(versions);
                }
                Ok(None) => {}
                Err(error) => {
                    attempted = true;
                    errors.push(error);
                }
            }
        }

        if found.is_empty() && attempted && !errors.is_empty() {
            return Err(errors.join("; "));
        }

        let mut versions: Vec<SemanticVersion> = found.into_iter().collect();
        versions.sort();

        ui::detail(format!(
            "Found {} candidate version{} for '{package}'",
            versions.len(),
            if versions.len() == 1 { "" } else { "s" }
        ));

        self.cache.insert(package.to_string(), versions.clone());
        Ok(versions)
    }
}

fn versions_from_source(source: &Source) -> Result<Option<Vec<SemanticVersion>>, String> {
    if let Some(index) = &source.index_url {
        if !source.index_match.is_empty() {
            return index_versions(index, &source.index_match).map(Some);
        }
    }

    match &source.source_url {
        SourceUri {
            scheme: SourceScheme::Git,
            url,
            git_ref,
        } => {
            let patterns = if !source.index_match.is_empty() {
                source.index_match.clone()
            } else if let Some(GitRef::Tag(pattern)) = git_ref {
                vec![pattern.clone()]
            } else {
                return Ok(None);
            };

            git_tag_versions(url, &patterns).map(Some)
        }
        SourceUri {
            scheme: SourceScheme::Http,
            url,
            ..
        } if source.index_match.is_empty()
            && source.source_match.is_some()
            && url.ends_with('/')
            && !url.contains('{') =>
        {
            http_index_versions(url, &[source.source_match.clone().unwrap()]).map(Some)
        }
        _ => Ok(None),
    }
}

fn index_versions(
    index: &SourceUri,
    patterns: &[String],
) -> Result<Vec<SemanticVersion>, String> {
    match index.scheme {
        SourceScheme::Http => http_index_versions(&index.url, patterns),
        SourceScheme::Git => git_tag_versions(&index.url, patterns),
        SourceScheme::File | SourceScheme::Local => Ok(Vec::new()),
    }
}

fn http_index_versions(
    url: &str,
    patterns: &[String],
) -> Result<Vec<SemanticVersion>, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(format!("unsupported HTTP index URL '{}'", url));
    }

    let body = run_capture(
        "curl",
        &[
            "-fsSL",
            "--proto",
            "=http,https",
            "--proto-redir",
            "=http,https",
            "--max-time",
            "30",
            "--",
            url,
        ],
    )?;

    let mut versions = BTreeSet::new();

    for candidate in listing_candidates(&body) {
        for pattern in patterns {
            if let Some(version) = match_pattern(pattern, &candidate) {
                versions.insert(version);
            }
        }
    }

    Ok(versions.into_iter().collect())
}

fn git_tag_versions(
    url: &str,
    patterns: &[String],
) -> Result<Vec<SemanticVersion>, String> {
    let output = run_capture_with_env(
        "git",
        &["ls-remote", "--tags", "--refs", url],
        &[("GIT_TERMINAL_PROMPT", "0")],
    )?;

    let mut versions = BTreeSet::new();

    for tag in output.lines().filter_map(parse_tag_ref) {
        for pattern in patterns {
            if let Some(version) = match_pattern(pattern, tag) {
                versions.insert(version);
            }
        }
    }

    Ok(versions.into_iter().collect())
}

fn parse_tag_ref(line: &str) -> Option<&str> {
    let reference = line.split_once('\t')?.1;
    let tag = reference.strip_prefix("refs/tags/")?;
    Some(tag.strip_suffix("^{}").unwrap_or(tag))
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
        let token = token.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']')
        });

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

#[derive(Clone, Debug)]
enum Token {
    Literal(char),
    Star,
    VersionComponent(usize),
}

fn match_pattern(pattern: &str, text: &str) -> Option<SemanticVersion> {
    let tokens = parse_pattern(pattern)?;
    let characters: Vec<char> = text.chars().collect();
    let mut captures = BTreeMap::new();

    if !match_tokens(&tokens, &characters, 0, 0, &mut captures) {
        return None;
    }

    let max_index = *captures.keys().max()?;
    let mut components = Vec::with_capacity(max_index);

    for index in 1..=max_index {
        components.push(*captures.get(&index)?);
    }

    Some(SemanticVersion::new(components))
}

fn parse_pattern(pattern: &str) -> Option<Vec<Token>> {
    let mut characters = pattern.chars().peekable();
    let mut tokens = Vec::new();

    while let Some(character) = characters.next() {
        match character {
            '{' => {
                let mut digits = String::new();

                while let Some(&next) = characters.peek() {
                    if next == '}' {
                        break;
                    }

                    if !next.is_ascii_digit() {
                        return None;
                    }

                    digits.push(next);
                    characters.next();
                }

                if characters.next() != Some('}') || digits.is_empty() {
                    return None;
                }

                let index = digits.parse::<usize>().ok()?;

                if index == 0 || index > 64 {
                    return None;
                }

                tokens.push(Token::VersionComponent(index));
            }
            '*' => tokens.push(Token::Star),
            literal => tokens.push(Token::Literal(literal)),
        }
    }

    Some(tokens)
}

fn match_tokens(
    tokens: &[Token],
    text: &[char],
    token_index: usize,
    text_index: usize,
    captures: &mut BTreeMap<usize, usize>,
) -> bool {
    if token_index == tokens.len() {
        return text_index == text.len();
    }

    match &tokens[token_index] {
        Token::Literal(expected) => {
            text_index < text.len()
                && text[text_index] == *expected
                && match_tokens(
                    tokens,
                    text,
                    token_index + 1,
                    text_index + 1,
                    captures,
                )
        }
        Token::Star => {
            for next_index in text_index..=text.len() {
                if match_tokens(tokens, text, token_index + 1, next_index, captures) {
                    return true;
                }
            }

            false
        }
        Token::VersionComponent(index) => {
            let mut end = text_index;

            while end < text.len() && text[end].is_ascii_digit() {
                end += 1;
            }

            if end == text_index {
                return false;
            }

            for split in (text_index + 1..=end).rev() {
                let digits: String = text[text_index..split].iter().collect();
                let Ok(value) = digits.parse::<usize>() else {
                    continue;
                };

                if let Some(&existing) = captures.get(index) {
                    if existing != value {
                        continue;
                    }
                }

                let previous = captures.insert(*index, value);

                if match_tokens(tokens, text, token_index + 1, split, captures) {
                    return true;
                }

                match previous {
                    Some(previous) => {
                        captures.insert(*index, previous);
                    }
                    None => {
                        captures.remove(index);
                    }
                }
            }

            false
        }
    }
}

fn run_capture(program: &str, args: &[&str]) -> Result<String, String> {
    run_capture_with_env(program, args, &[])
}

fn run_capture_with_env(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Result<String, String> {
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
