//! Read changed R blobs without checking out another revision or modifying the index.
pub mod package;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub enum Request<'a> {
    Staged,
    Worktree(&'a str),
    Revisions { base: &'a str, head: &'a str },
}

pub struct Diff {
    pub base: String,
    pub head: String,
    pub files: Vec<File>,
    root: PathBuf,
    namespaces: BTreeSet<PathBuf>,
}

pub struct File {
    pub path: PathBuf,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

#[derive(Default)]
struct Edit {
    old: Option<String>,
    new: Option<String>,
    local: bool,
}

fn git() -> Command {
    let mut command = Command::new("git");
    command.args([
        "--literal-pathspecs",
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
    ]);
    command
}

fn checked(result: std::io::Result<Output>) -> Result<Vec<u8>, String> {
    let output = result.map_err(|e| format!("cannot run Git: {e}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Git {}: {}", output.status, message.trim()));
    }
    Ok(output.stdout)
}

fn line(args: &[&str]) -> Result<String, String> {
    let output = checked(git().args(args).output())?;
    let text = std::str::from_utf8(&output).map_err(|e| e.to_string())?;
    Ok(text.trim_end_matches(['\r', '\n']).to_string())
}

fn commit(rev: &str) -> Result<String, String> {
    line(&[
        "rev-parse",
        "--verify",
        "--end-of-options",
        &format!("{rev}^{{commit}}"),
    ])
    .map_err(|e| format!("cannot resolve revision {rev:?}: {e}"))
}

pub fn read(request: Request<'_>, paths: &[PathBuf]) -> Result<Diff, String> {
    let mut diff = git();
    diff.args([
        "diff",
        "--raw",
        "--no-abbrev",
        "-z",
        "--no-relative",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
    ]);
    let (base, head) = match request {
        Request::Staged => {
            diff.arg("--cached");
            (commit("HEAD")?, "index".to_owned())
        }
        Request::Worktree(rev) => (commit(rev)?, "worktree".to_owned()),
        Request::Revisions { base, head } => {
            let head = commit(head)?;
            let ancestor = line(&["merge-base", &commit(base)?, &head])
                .map_err(|e| format!("cannot find a merge base, check checkout history: {e}"))?;
            (ancestor, head)
        }
    };
    diff.arg(&base);
    if matches!(request, Request::Revisions { .. }) {
        diff.arg(&head);
    }
    let mut selected = paths.to_vec();
    for dir in paths.iter().filter(|p| p.ends_with("R")) {
        selected.push(dir.with_file_name("NAMESPACE"));
    }
    let raw = checked(diff.arg("--").args(&selected).output())?;
    let local = matches!(request, Request::Worktree(_));
    let mut namespaces = BTreeSet::new();
    let mut edits = parse_diff(&raw, local, &mut namespaces)?;
    if local {
        let untracked = checked(
            git()
                .args([
                    "ls-files",
                    "--others",
                    "--exclude-standard",
                    "--full-name",
                    "-z",
                    "--",
                ])
                .args(&selected)
                .output(),
        )?;
        for path in untracked.split(|&b| b == 0).filter(|p| !p.is_empty()) {
            if let Some(path) = changed_source(path, &mut namespaces)? {
                // A staged deletion may have been recreated as an untracked file.
                edits.entry(path).or_default().local = true;
            }
        }
    }
    let root = PathBuf::from(line(&["rev-parse", "--show-toplevel"])?);
    let ids = edits
        .values()
        .flat_map(|edit| edit.old.iter().chain(&edit.new))
        .collect();
    let blobs = read_blobs(ids)?;
    let mut files = Vec::new();
    for (path, edit) in edits {
        let before = edit.old.map(|id| blobs[&id].clone());
        let after = if edit.local {
            Some(read_local(&root, &path)?)
        } else {
            edit.new.map(|id| blobs[&id].clone())
        };
        files.push(File {
            path,
            before,
            after,
        });
    }
    Ok(Diff {
        base,
        head,
        files,
        root,
        namespaces,
    })
}

fn changed_source(
    bytes: &[u8],
    namespaces: &mut BTreeSet<PathBuf>,
) -> Result<Option<PathBuf>, String> {
    if bytes == b"NAMESPACE" || bytes.ends_with(b"/NAMESPACE") {
        namespaces.insert(checked_path(bytes)?);
        return Ok(None);
    }
    r_path(bytes)
}

fn r_path(bytes: &[u8]) -> Result<Option<PathBuf>, String> {
    if !bytes.ends_with(b".R") && !bytes.ends_with(b".r") {
        return Ok(None);
    }
    checked_path(bytes).map(Some)
}

fn checked_path(bytes: &[u8]) -> Result<PathBuf, String> {
    let name = std::str::from_utf8(bytes).map_err(|_| "non-UTF-8 R file path")?;
    let path = PathBuf::from(name);
    if path
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(format!("unexpected repository path {name:?}"));
    }
    Ok(path)
}

fn read_local(root: &Path, path: &Path) -> Result<Vec<u8>, String> {
    let mut full = root.to_path_buf();
    for part in path.components() {
        full.push(part);
        let meta = fs::symlink_metadata(&full).map_err(|e| format!("{}: {e}", full.display()))?;
        if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
            return Err(format!("cannot score non-regular path {}", full.display()));
        }
    }
    fs::read(&full).map_err(|e| format!("{}: {e}", full.display()))
}

fn parse_diff(
    raw: &[u8],
    local: bool,
    namespaces: &mut BTreeSet<PathBuf>,
) -> Result<BTreeMap<PathBuf, Edit>, String> {
    let mut edits = BTreeMap::new();
    let mut fields = raw.split(|&b| b == 0);
    // --raw -z --no-renames emits one header and one literal path per entry.
    while let Some(header) = fields.next().filter(|h| !h.is_empty()) {
        let path = fields.next().ok_or("truncated Git diff")?;
        let Some(path) = changed_source(path, namespaces)? else {
            continue;
        };
        let header = std::str::from_utf8(header).map_err(|e| e.to_string())?;
        let parts: Vec<_> = header
            .trim_start_matches(':')
            .split_ascii_whitespace()
            .collect();
        let [old_mode, new_mode, old, new, status] = parts.as_slice() else {
            return Err(format!("unexpected Git diff entry: {header}"));
        };
        if !matches!(*status, "A" | "M" | "D" | "T")
            || [old_mode, new_mode]
                .iter()
                .any(|&&mode| !matches!(mode, "000000" | "100644" | "100755"))
        {
            return Err(format!(
                "unresolved or non-regular R file: {}",
                path.display()
            ));
        }
        edits.insert(
            path,
            Edit {
                old: (*old_mode != "000000").then(|| old.to_string()),
                new: (!local && *new_mode != "000000").then(|| new.to_string()),
                local: local && *new_mode != "000000",
            },
        );
    }
    Ok(edits)
}

// One process per comparison. Drain stdout while writing requests so that
// large diffs cannot deadlock when both pipe buffers fill.
fn read_blobs(ids: BTreeSet<&String>) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut blobs = BTreeMap::new();
    if ids.is_empty() {
        return Ok(blobs);
    }
    let mut child = git()
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().unwrap();
    let bytes = std::thread::scope(|s| {
        let requests = &ids;
        let writer = s.spawn(move || {
            for id in requests {
                writeln!(input, "{id}")?;
            }
            Ok::<_, std::io::Error>(())
        });
        let result = checked(child.wait_with_output());
        writer.join().unwrap().map_err(|e| e.to_string())?;
        result
    })?;
    let mut remaining = bytes.as_slice();
    for id in ids {
        let end = remaining
            .iter()
            .position(|&b| b == b'\n')
            .ok_or("missing Git blob header")?;
        let length = std::str::from_utf8(&remaining[..end])
            .ok()
            .and_then(|line| line.strip_prefix(&format!("{id} blob ")))
            .and_then(|size| size.parse::<usize>().ok())
            .ok_or_else(|| format!("unavailable Git blob {id}"))?;
        remaining = &remaining[end + 1..];
        if remaining.get(length) != Some(&b'\n') {
            return Err(format!("truncated Git blob {id}"));
        }
        blobs.insert(id.clone(), remaining[..length].to_vec());
        remaining = &remaining[length + 1..];
    }
    Ok(blobs)
}
