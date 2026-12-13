//! Build both package indexes from the same revisions used for score changes.
//! A wrapper's target can be in an unchanged file, and a NAMESPACE-only edit
//! can change which functions are private.
use super::{checked, git, r_path, read_blobs, read_local};
use knalr::{Forwarding, PackageIndex};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub fn new_findings(paths: &[PathBuf], base: &str, head: &str) -> Result<Vec<Forwarding>, String> {
    if !matches!(paths, [p] if p == Path::new(".") || p == Path::new("R")) {
        return Err(
            "run Git comparisons with --forwarders from the package root, with path . or R".into(),
        );
    }
    let previous = findings(base).map_err(|e| format!("base package: {e}"))?;
    let current = findings(head).map_err(|e| format!("head package: {e}"))?;
    // Moving a helper within the package does not create another layer.
    let known: BTreeSet<_> = previous.iter().map(identity).collect();
    Ok(current
        .into_iter()
        .filter(|note| !known.contains(&identity(note)))
        .collect())
}

fn identity(note: &Forwarding) -> (usize, Vec<&str>) {
    (
        note.arguments,
        note.chain.iter().map(|site| site.name.as_str()).collect(),
    )
}

fn findings(rev: &str) -> Result<Vec<Forwarding>, String> {
    let mut files = match rev {
        "worktree" => worktree()?,
        _ => tracked(rev)?,
    };
    let namespace = files
        .remove(Path::new("NAMESPACE"))
        .ok_or("missing NAMESPACE")?;
    let text = std::str::from_utf8(&namespace).map_err(|e| format!("NAMESPACE: {e}"))?;
    let mut index = PackageIndex::new(text).map_err(|e| format!("NAMESPACE: {}", e.message))?;
    for (path, bytes) in files {
        let source = std::str::from_utf8(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        index
            .index_file(&path, source)
            .map_err(|e| format!("{}: {}", path.display(), e.message))?;
    }
    Ok(index.findings())
}

fn package_path(path: &[u8]) -> Result<Option<PathBuf>, String> {
    if path == b"NAMESPACE" {
        return Ok(Some("NAMESPACE".into()));
    }
    Ok(r_path(path)?.filter(|path| path.parent() == Some(Path::new("R"))))
}

type Files = BTreeMap<PathBuf, Vec<u8>>;

fn worktree() -> Result<Files, String> {
    let output = checked(
        git()
            .args([
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                "R",
                "NAMESPACE",
            ])
            .output(),
    )?;
    let mut files = BTreeMap::new();
    for path in output.split(|&x| x == 0) {
        let Some(path) = package_path(path)? else {
            continue;
        };
        if path.try_exists().map_err(|e| e.to_string())? {
            files.insert(path.clone(), read_local(Path::new("."), &path)?);
        }
    }
    Ok(files)
}

fn tracked(rev: &str) -> Result<Files, String> {
    let mut list = git();
    if rev == "index" {
        list.args(["ls-files", "--stage"]);
    } else {
        list.args(["ls-tree", "-r", rev]);
    }
    let output = checked(list.args(["-z", "--", "R", "NAMESPACE"]).output())?;
    let mut objects = BTreeMap::new();
    for entry in output.split(|&x| x == 0).filter(|row| !row.is_empty()) {
        let tab = entry
            .iter()
            .position(|&b| b == b'\t')
            .ok_or("invalid Git listing")?;
        let Some(path) = package_path(&entry[tab + 1..])? else {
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
