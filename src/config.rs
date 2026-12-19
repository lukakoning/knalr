//! One policy per invocation. Both sides of a comparison use the same policy.
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use knalr::{UnitKind, Weights};
use serde::{Deserialize, Serialize};

pub const DEFAULT_LIMIT: usize = 15;
pub const FILE: &str = "knalr.toml";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct Settings {
    max_complexity: Option<usize>,
    limits: BTreeMap<UnitKind, usize>,
    weights: Weights,
    report: ReportSettings,
    include: Option<Vec<String>>,
    exclude: Vec<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReportSettings {
    pub highlights: NonZeroUsize,
    pub suggestions: bool,
}

impl Default for ReportSettings {
    fn default() -> Self {
        Self {
            highlights: NonZeroUsize::new(3).unwrap(),
            suggestions: true,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Limits {
    pub max_complexity: usize,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub limits: BTreeMap<UnitKind, usize>,
}

impl Limits {
    pub fn uniform(max_complexity: usize) -> Self {
        Self {
            max_complexity,
            limits: BTreeMap::new(),
        }
    }

    pub fn effective(&self, unit: UnitKind) -> usize {
        self.limits
            .get(&unit)
            .copied()
            .unwrap_or(self.max_complexity)
    }
}

#[derive(Clone)]
pub struct Policy {
    root: PathBuf,
    include: Gitignore,
    exclude: Gitignore,
    pub thresholds: Limits,
    pub weights: Weights,
    pub report: ReportSettings,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            include: Gitignore::empty(),
            exclude: Gitignore::empty(),
            thresholds: Limits::uniform(DEFAULT_LIMIT),
            weights: Weights::default(),
            report: ReportSettings::default(),
        }
    }
}

fn patterns(key: &str, values: Vec<String>) -> Result<Gitignore, String> {
    let mut builder = GitignoreBuilder::new("");
    builder.allow_unclosed_class(false);
    for pattern in values {
        if pattern.trim().is_empty()
            || pattern.starts_with(['!', '#'])
            || pattern.contains(['\n', '\r'])
        {
            return Err(format!("{key}: expected a file pattern, got {pattern:?}"));
        }
        builder
            .add_line(None, &pattern)
            .map_err(|e| format!("{key}: {e}"))?;
    }
    builder.build().map_err(|e| format!("{key}: {e}"))
}

impl Policy {
    pub fn parse(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let settings: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
        if settings.include.as_ref().is_some_and(Vec::is_empty) {
            return Err("include: supply at least one pattern or omit this setting".into());
        }
        Ok(Self {
            root: path.parent().unwrap_or(Path::new("")).to_owned(),
            thresholds: Limits {
                max_complexity: settings.max_complexity.unwrap_or(DEFAULT_LIMIT),
                limits: settings.limits,
            },
            include: patterns("include", settings.include.unwrap_or_default())?,
            weights: settings.weights,
            report: settings.report,
            exclude: patterns("exclude", settings.exclude)?,
        })
    }

    pub fn excludes(&self, path: &Path) -> bool {
        self.matches(&self.exclude, path, false)
            || (!self.include.is_empty() && !self.matches(&self.include, path, false))
    }

    pub fn excludes_directory(&self, path: &Path) -> bool {
        // A deeper file can match even when its parent directory doesn't.
        !self.exclude.is_empty()
            && path
                .canonicalize()
                .is_ok_and(|dir| self.matches(&self.exclude, &dir, true))
    }

    fn matches(&self, patterns: &Gitignore, path: &Path, is_dir: bool) -> bool {
        !patterns.is_empty()
            && path.strip_prefix(&self.root).is_ok_and(|relative| {
                patterns
                    .matched_path_or_any_parents(relative, is_dir)
                    .is_ignore()
            })
    }

    pub fn discover(paths: &[PathBuf]) -> Result<Self, (PathBuf, String)> {
        let start = match paths {
            [one] => one.as_path(),
            _ => Path::new("."),
        };
        // Leave missing paths to the scanner, which reports each invalid input.
        let mut start = start
            .canonicalize()
            .or_else(|_| Path::new(".").canonicalize())
            .map_err(|e| (start.to_owned(), e.to_string()))?;
        if !start.is_dir() {
            start.pop();
        }
        for dir in start.ancestors() {
            let path = dir.join(FILE);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if !metadata.is_file() => {
                    return Err((path, "expected a regular configuration file".into()));
                }
                Ok(_) => {
                    let bytes = fs::read(&path).map_err(|e| (path.clone(), e.to_string()))?;
                    return Self::parse(&path, &bytes).map_err(|e| (path, e));
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err((path, e.to_string())),
            }
            if dir.join(".git").exists() {
                break;
            }
        }
        Ok(Self::default())
    }
}
