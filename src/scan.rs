use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use ignore::{DirEntry, WalkBuilder};
use knalr::{AnalysisError, Chunks, Region, Weights, analyze_with_weights, supports};
use serde::Serialize;

use crate::{
    config::{DEFAULT_LIMIT, Limits, Policy},
    output,
};

#[derive(Serialize)]
pub struct Report {
    #[serde(flatten)]
    versions: output::Versions,
    #[serde(flatten)]
    pub thresholds: Limits,
    #[serde(skip_serializing_if = "Weights::is_empty")]
    pub weights: Weights,
    pub above_limit: usize,
    pub files_scored: usize,
    pub chunks: Chunks,
    pub files: Vec<FileScore>,
    pub errors: Vec<Failure>,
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

pub fn check(options: &crate::Options) -> Report {
    let paths = &options.paths;
    let limit = options.max_complexity;
    let explain = options.explain;
    let input = options.stdin_filename.as_deref();
    let folder = input.map(|path| {
        path.parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_path_buf()
    });
    let policy = match Policy::discover(
        folder
            .as_ref()
            .map_or(paths.as_slice(), std::slice::from_ref),
    ) {
        Ok(policy) => policy,
        Err((path, error)) => {
            return Report {
                versions: output::VERSIONS,
                thresholds: Limits::uniform(limit.unwrap_or(DEFAULT_LIMIT)),
                weights: Weights::default(),
                above_limit: 0,
                files_scored: 0,
                chunks: Chunks::default(),
                files: vec![],
                errors: vec![Failure::new(&path, error)],
            };
        }
    };
    let mut errors = Vec::new();
    let mut sources = BTreeMap::new();
    let mut found_source = false;
    let pruned = Arc::new(AtomicBool::new(false));
    if let Some(path) = input {
        found_source = true;
        if !supports(path) {
            errors.push(Failure::new(
                path,
                "expected a .R, .Rmd or .qmd virtual filename",
            ));
        } else {
            match folder.unwrap().canonicalize() {
                Ok(dir) => {
                    let key = dir.join(path.file_name().unwrap());
                    if !policy.excludes(&key) {
                        sources.insert(key, path.to_owned());
                    }
                }
                Err(e) => errors.push(Failure::new(path, e)),
            }
        }
    }
    for root in paths.iter().filter(|_| input.is_none()) {
        if root.is_dir() && policy.excludes_directory(root) {
            found_source = true;
            continue;
        }
        let filter = policy.clone();
        let skipped = Arc::clone(&pruned);
        let walker = WalkBuilder::new(root)
            .git_global(false)
            .git_exclude(false)
            .require_git(false)
            .filter_entry(move |entry| {
                if !include_entry(entry) {
                    return false;
                }
                if entry.file_type().is_some_and(|ty| ty.is_dir())
                    && filter.excludes_directory(entry.path())
                {
                    skipped.store(true, Ordering::Relaxed);
                    return false;
                }
                true
            })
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
            if !entry.file_type().is_some_and(|ty| ty.is_file()) || !supports(path) {
                if entry.depth() == 0 {
                    errors.push(Failure::new(
                        path,
                        "expected a regular .R, .Rmd or .qmd file",
                    ));
                }
                continue;
            }
            found_source = true;
            match path.canonicalize() {
                Ok(key) if policy.excludes(&key) => continue,
                Ok(key) => {
                    sources.entry(key).or_insert_with(|| path.to_owned());
                }
                Err(err) => errors.push(Failure::new(path, err)),
            }
        }
    }
    if !found_source && !pruned.load(Ordering::Relaxed) && errors.is_empty() {
        errors.push(Failure::new(&paths[0], "no R source files found"));
    }
    let thresholds = limit.map_or(policy.thresholds, Limits::uniform);
    let mut files = Vec::new();
    let mut files_scored = 0;
    let mut chunks = Chunks::default();
    let mut above_limit = 0;
    for path in sources.into_values() {
        let contents = if input.is_some() {
            std::io::read_to_string(std::io::stdin().lock())
        } else {
            fs::read_to_string(&path)
        };
        let source = match contents {
            Ok(source) => source,
            Err(err) => {
                errors.push(Failure::new(&path, err));
                continue;
            }
        };
        match analyze_with_weights(
            &path,
            &source,
            options.summary || explain || options.advisories,
            &mut chunks,
            &policy.weights,
        ) {
            Ok(None) => continue,
            Ok(Some(mut regions)) => {
                files_scored += 1;
                regions.retain_mut(|region| {
                    let finding = region.score > thresholds.effective(region.unit);
                    if !finding && !explain && !options.summary {
                        if !options.advisories {
                            return false;
                        }
                        region.advisories = region.review_notes(None);
                        if region.advisories.is_empty() {
                            return false;
                        }
                    }
                    above_limit += usize::from(finding);
                    output::prepare(region, policy.report, explain, finding, None);
                    if options.summary {
                        region.contributions.clear();
                    }
                    true
                });
                if !regions.is_empty() || explain || options.summary {
                    files.push(FileScore { path, regions });
                }
            }
            Err(issue) => errors.push(Failure { path, issue }),
        }
    }
    errors.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.issue.message.cmp(&b.issue.message))
    });
    Report {
        versions: output::VERSIONS,
        files_scored,
        chunks,
        thresholds,
        weights: policy.weights,
        above_limit,
        files,
        errors,
    }
}

fn include_entry(entry: &DirEntry) -> bool {
    entry.depth() == 0
        || !entry.file_type().is_some_and(|ty| ty.is_dir())
        || !matches!(
            entry.file_name().to_str(),
            Some("target" | "renv" | "packrat" | "node_modules")
        )
}
