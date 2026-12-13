//! Build both package indexes from the same revisions used for score changes.
//! A wrapper's target can be in an unchanged file, and a NAMESPACE-only edit
//! can change which functions are private.
use super::{Diff, checked, git, r_path, read_blobs, read_local};
use knalr::{Forwarding, PackageIndex};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub fn new_findings(diff: &Diff) -> Result<Vec<Forwarding>, String> {
    let dirs: BTreeSet<_> = diff
        .files
        .iter()
        .filter_map(|file| file.path.parent().map(Path::to_owned))
        .chain(diff.namespaces.iter().map(|ns| ns.with_file_name("R")))
        .collect();
    if dirs.is_empty() {
        return Ok(Vec::new());
    }
    let previous = findings(diff, &dirs, &diff.base).map_err(|e| format!("base: {e}"))?;
    let current = findings(diff, &dirs, &diff.head).map_err(|e| format!("head: {e}"))?;
    // Moving a helper within a directory does not create another layer.
    let known: BTreeSet<_> = previous.iter().map(identity).collect();
    let touched: BTreeSet<_> = diff.files.iter().map(|f| f.path.as_path()).collect();
    Ok(current
        .into_iter()
        .filter(|note| {
            let dir = note.chain[0].path.parent().unwrap();
            let exports_changed =
                dir.ends_with("R") && diff.namespaces.contains(&dir.with_file_name("NAMESPACE"));
            (exports_changed
                || note
                    .chain
                    .iter()
                    .any(|site| touched.contains(site.path.as_path())))
                && !known.contains(&identity(note))
        })
        .collect())
}

fn identity(note: &Forwarding) -> (Option<&Path>, usize, Vec<&str>) {
    (
        note.chain[0].path.parent(),
        note.arguments,
        note.chain.iter().map(|site| site.name.as_str()).collect(),
    )
}

fn findings(diff: &Diff, dirs: &BTreeSet<PathBuf>, rev: &str) -> Result<Vec<Forwarding>, String> {
    let files = if rev == "worktree" {
        worktree(&diff.root, dirs)?
    } else {
        tracked(&diff.root, dirs, rev)?
    };
    let mut indexes = BTreeMap::new();
    for dir in dirs {
        let index = if dir.ends_with("R") {
            let ns = dir.with_file_name("NAMESPACE");
            let bytes = files.get(&ns).map(Vec::as_slice).unwrap_or_default();
            let text = std::str::from_utf8(bytes).map_err(|e| format!("{}: {e}", ns.display()))?;
            PackageIndex::new(text).map_err(|e| format!("{}: {}", ns.display(), e.message))?
        } else {
            PackageIndex::default()
        };
        indexes.insert(dir.clone(), index);
    }
    for (path, bytes) in files {
        if path.ends_with("NAMESPACE") {
            continue;
        }
        let dir = path.parent().unwrap();
        let Some(index) = indexes.get_mut(dir) else {
            continue;
        };
        // An unparseable sibling makes binding resolution unreliable. Skip
        // this directory's notes. Changed files still undergo full scoring.
        if std::str::from_utf8(&bytes)
            .ok()
            .and_then(|text| index.index_file(&path, text).ok())
            .is_none()
        {
            indexes.remove(dir);
        }
    }
    Ok(indexes.values().flat_map(PackageIndex::findings).collect())
}

fn package_path(path: &[u8], dirs: &BTreeSet<PathBuf>) -> Result<Option<PathBuf>, String> {
    if path == b"NAMESPACE" || path.ends_with(b"/NAMESPACE") {
        let ns = super::checked_path(path)?;
        return Ok(dirs.contains(&ns.with_file_name("R")).then_some(ns));
    }
    Ok(r_path(path)?.filter(|path| path.parent().is_some_and(|p| dirs.contains(p))))
}

type Files = BTreeMap<PathBuf, Vec<u8>>;

fn worktree(root: &Path, dirs: &BTreeSet<PathBuf>) -> Result<Files, String> {
    let output = checked(
        git()
            .current_dir(root)
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--full-name",
            ])
            .output(),
    )?;
    let mut files = BTreeMap::new();
    for path in output.split(|&x| x == 0) {
        let Some(path) = package_path(path, dirs)? else {
            continue;
        };
        if root.join(&path).try_exists().map_err(|e| e.to_string())? {
            files.insert(path.clone(), read_local(root, &path)?);
        }
    }
    Ok(files)
}

fn tracked(root: &Path, dirs: &BTreeSet<PathBuf>, rev: &str) -> Result<Files, String> {
    let mut list = git();
    list.current_dir(root);
    if rev == "index" {
        list.args(["ls-files", "--stage"]);
    } else {
        list.args(["ls-tree", "-r", rev]);
    }
    let output = checked(list.arg("-z").output())?;
    let mut objects = BTreeMap::new();
    for entry in output.split(|&x| x == 0).filter(|row| !row.is_empty()) {
        let tab = entry
            .iter()
            .position(|&b| b == b'\t')
            .ok_or("invalid Git listing")?;
        let Some(path) = package_path(&entry[tab + 1..], dirs)? else {
            continue;
        };
        let header = std::str::from_utf8(&entry[..tab]).map_err(|e| e.to_string())?;
        let fields: Vec<_> = header.split_ascii_whitespace().collect();
        let id = match fields.as_slice() {
            ["100644" | "100755", "blob", id] | ["100644" | "100755", id, "0"] => id,
            _ => return Err(format!("unresolved or non-regular file {}", path.display())),
        };
        objects.insert(path, id.to_string());
    }
    let blobs = read_blobs(objects.values().collect())?;
    Ok(objects
        .into_iter()
        .map(|(path, id)| (path, blobs[&id].clone()))
        .collect())
}
