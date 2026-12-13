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

pub fn check(paths: &[PathBuf], max_complexity: usize, forwarders: bool) -> Report {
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
    let mut index = if forwarders && errors.is_empty() {
        match package(paths, &sources) {
            Ok(index) => Some(index),
            Err(error) => {
                errors.push(error);
                None
            }
        }
    } else {
        None
    };
    let mut files = Vec::new();
    for (canonical, path) in sources {
        let source = match fs::read_to_string(&path) {
            Ok(source) => source,
            Err(err) => {
                errors.push(Failure::new(&path, err));
                continue;
            }
        };
        let result = match &mut index {
            Some((dir, index)) if canonical.parent() == Some(dir.as_path()) => {
                index.analyze_file(&path, &source)
            }
            _ => analyze(&source),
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
        forwarding: index
            .filter(|_| errors.is_empty())
            .map(|(_, index)| index.findings()),
        max_complexity,
        above_limit,
        files,
        errors,
    }
}

fn package(
    paths: &[PathBuf],
    sources: &BTreeMap<PathBuf, PathBuf>,
) -> Result<(PathBuf, PackageIndex), Failure> {
    let expected = || {
        Failure::new(
            &paths[0],
            "--forwarders needs one R package root or its R directory with a NAMESPACE file",
        )
    };
    let [path] = paths else {
        return Err(expected());
    };
    let root = path.canonicalize().map_err(|_| expected())?;
    let package = if root.ends_with("R") && !root.join("NAMESPACE").is_file() {
        root.parent().ok_or_else(expected)?
    } else {
        &root
    };
    let dir = package.join("R");
    if !sources
        .keys()
        .any(|key| key.parent() == Some(dir.as_path()))
    {
        return Err(expected());
    }
    let namespace = package.join("NAMESPACE");
    let metadata = fs::symlink_metadata(&namespace).map_err(|err| Failure::new(&namespace, err))?;
    if !metadata.is_file() {
        return Err(expected());
    }
    let source = fs::read_to_string(&namespace).map_err(|err| Failure::new(&namespace, err))?;
    let index = PackageIndex::new(&source).map_err(|issue| Failure {
        path: namespace,
        issue,
    })?;
    Ok((dir, index))
}

fn include_entry(entry: &DirEntry) -> bool {
    entry.depth() == 0
        || !entry.file_type().is_some_and(|ty| ty.is_dir())
        || !matches!(
            entry.file_name().to_str(),
            Some("target" | "renv" | "packrat" | "node_modules")
        )
}
