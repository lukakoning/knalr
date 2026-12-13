use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::{DirEntry, WalkBuilder};
use knalr::{AnalysisError, Forwarding, PackageIndex, Region, analyze};
use serde::Serialize;

#[derive(Serialize)]
pub struct Report {
    schema_version: u8,
    pub max_complexity: usize,
    pub above_limit: usize,
    pub files: Vec<FileScore>,
    pub errors: Vec<Failure>,
    pub forwarding: Option<Vec<Forwarding>>,
}

#[derive(Serialize)]
pub struct FileScore {
    pub path: PathBuf,
    pub regions: Vec<Region>,
}

#[derive(Serialize)]
pub struct Failure {
    pub path: PathBuf,
    #[serde(flatten)]
    pub issue: AnalysisError,
}

impl Failure {
    fn new(path: &Path, message: impl ToString) -> Self {
        Self {
            path: path.into(),
            issue: AnalysisError {
                at: None,
                message: message.to_string(),
            },
        }
    }
}

pub fn check(paths: &[PathBuf], max_complexity: usize) -> Report {
    let mut errors = Vec::new();
    let mut sources = BTreeMap::new();
    for root in paths {
        let walker = WalkBuilder::new(root)
            .git_global(false)
            .git_exclude(false)
            .require_git(false)
            .filter_entry(include_entry)
            .build();
        for entry in walker {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    errors.push(Failure::new(root, err));
                    continue;
                }
            };
            let path = entry.path();
            if let Some(err) = entry.error() {
                errors.push(Failure::new(path, err));
            }
            if entry.file_type().is_some_and(|ty| ty.is_dir()) {
                continue;
            }
            if !entry.file_type().is_some_and(|ty| ty.is_file())
                || !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("r"))
            {
                if entry.depth() == 0 {
                    errors.push(Failure::new(path, "expected a regular .R or .r file"));
                }
                continue;
            }
            match path.canonicalize() {
                Ok(key) => {
                    sources.entry(key).or_insert_with(|| path.to_owned());
                }
                Err(err) => errors.push(Failure::new(path, err)),
            }
        }
    }
    if sources.is_empty() && errors.is_empty() {
        errors.push(Failure::new(&paths[0], "no R source files found"));
    }
    // Only link calls within a directory. Test helpers and unrelated scripts
    // often share names with package functions.
    let mut indexes = BTreeMap::new();
    let mut files = Vec::new();
    for (canonical, path) in sources {
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(err) => {
                errors.push(Failure::new(&path, err));
                continue;
            }
        };
        let dir = canonical.parent().unwrap();
        let index = indexes
            .entry(dir.to_owned())
            .or_insert_with(|| match directory_index(dir) {
                Ok(index) => Some(index),
                Err(error) => {
                    errors.push(error);
                    None
                }
            });
        let result = match index {
            Some(index) => index.analyze_file(&path, &source),
            None => analyze(&source),
        };
        match result {
            Ok(regions) => files.push(FileScore { path, regions }),
            Err(issue) => errors.push(Failure { path, issue }),
        }
    }
    errors.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.issue.message.cmp(&b.issue.message))
    });
    let above_limit = files
        .iter()
        .flat_map(|file| &file.regions)
        .filter(|region| region.score > max_complexity)
        .count();
    Report {
        schema_version: 1,
        forwarding: errors.is_empty().then(|| {
            indexes
                .values()
                .flatten()
                .flat_map(PackageIndex::findings)
                .collect()
        }),
        max_complexity,
        above_limit,
        files,
        errors,
    }
}

fn directory_index(dir: &Path) -> Result<PackageIndex, Failure> {
    let Some(root) = dir.parent().filter(|_| dir.ends_with("R")) else {
        return Ok(PackageIndex::default());
    };
    let namespace = root.join("NAMESPACE");
    match fs::symlink_metadata(&namespace) {
        Ok(meta) if !meta.is_file() => {
            return Err(Failure::new(
                &namespace,
                "expected a regular NAMESPACE file",
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PackageIndex::default()),
        Err(e) => return Err(Failure::new(&namespace, e)),
    }
    let source = fs::read_to_string(&namespace).map_err(|e| Failure::new(&namespace, e))?;
    PackageIndex::new(&source).map_err(|issue| Failure {
        path: namespace,
        issue,
    })
}

fn include_entry(entry: &DirEntry) -> bool {
    entry.depth() == 0
        || !entry.file_type().is_some_and(|ty| ty.is_dir())
        || !matches!(
            entry.file_name().to_str(),
            Some("target" | "renv" | "packrat" | "node_modules")
        )
}
