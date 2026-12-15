//! One policy per invocation. Both sides of a comparison use the same policy.
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Deserialize;

pub const DEFAULT_LIMIT: usize = 15;
pub const FILE: &str = "knalr.toml";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
struct Settings {
    max_complexity: Option<usize>,
    exclude: Vec<String>,
}

pub struct Policy {
    root: PathBuf,
    exclude: Gitignore,
    pub limit: Option<usize>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            exclude: Gitignore::empty(),
            limit: None,
        }
    }
}

impl Policy {
    pub fn parse(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let settings: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut builder = GitignoreBuilder::new("");
        builder.allow_unclosed_class(false);
        for pattern in settings.exclude {
            if pattern.trim().is_empty()
                || pattern.starts_with(['!', '#'])
                || pattern.contains(['\n', '\r'])
            {
                return Err(format!("expected an exclusion pattern, got {pattern:?}"));
            }
            builder
                .add_line(None, &pattern)
                .map_err(|e| format!("exclude: {e}"))?;
        }
        Ok(Self {
            root: path.parent().unwrap_or(Path::new("")).to_owned(),
            limit: settings.max_complexity,
            exclude: builder.build().map_err(|e| e.to_string())?,
        })
    }

    pub fn excludes(&self, path: &Path) -> bool {
        !self.exclude.is_empty()
            && path.strip_prefix(&self.root).is_ok_and(|relative| {
                self.exclude
                    .matched_path_or_any_parents(relative, false)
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
