use std::{fs, path::Path, process::Command};

use serde_json::Value;

struct Repo(tempfile::TempDir);

const FILE: &str = "R/check with spaces.R";
const FLAT: &str = "check <- function(x) if (x) 1\n";
const NESTED: &str = "check <- function(x) if (x) if (y) 1\n";

impl Repo {
    fn new(source: &str) -> Self {
        let repo = Repo(tempfile::tempdir().unwrap());
        repo.git(&["init", "-q"]);
        fs::create_dir(repo.0.path().join("R")).unwrap();
        repo.write(FILE, source);
        repo.commit();
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(self.0.path())
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=disabled-hooks",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().into()
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.path().join(name), text).unwrap();
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "fixture"]);
    }

    fn check(&self, args: &[&str], code: i32) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_knalr"))
            .current_dir(self.0.path())
            .args(["check", "--format", "json", "--max-complexity", "1"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{out:?}");
        assert!(out.stderr.is_empty(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

#[test]
fn staged_analysis_ignores_a_repaired_worktree() {
    let repo = Repo::new(FLAT);
    repo.write(FILE, NESTED);
    repo.git(&["add", FILE]);
    repo.write(FILE, FLAT);
    let result = repo.check(&["R", "--staged", "--fail"], 1);
    assert_eq!(result["head"], "index");
    assert_eq!(result["regressions"], 1);
    assert_eq!(result["changes"][0]["before"]["score"], 1);
    assert_eq!(result["changes"][0]["after"]["score"], 3);
    assert_eq!(
        repo.check(&["--base", "HEAD", "--fail"], 0)["regressions"],
        0
    );
    repo.write(FILE, "invalid(");
    repo.check(&["--staged"], 0);
    repo.check(&["--base", "HEAD"], 2);
}

#[test]
fn compares_merge_base_with_exact_head_even_when_base_advanced() {
    let repo = Repo::new(FLAT);
    let common = repo.git(&["rev-parse", "HEAD"]);
    repo.write(FILE, NESTED);
    repo.commit();
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "--detach", &common]);
    repo.write(FILE, "check <- function(x) if (x) if(y) if(z) 0");
    repo.commit();
    repo.write(FILE, "invalid(");
    let report = repo.check(&["--base", "HEAD", "--head", &head, "--fail"], 1);
    assert_eq!(report["base"], common);
    assert_eq!(report["head"], head);
    assert_eq!(report["changes"][0]["kind"], "increased");
}

#[test]
fn untracked_copies_path_limits_and_renames() {
    let repo = Repo::new(NESTED);
    repo.write("copy.r", NESTED);
    repo.write(".gitignore", "ignored.R\n");
    repo.write("ignored.R", "broken(");
    assert_eq!(
        repo.check(&["R", "--base", "HEAD", "--fail"], 0)["files_changed"],
        0
    );
    assert_eq!(
        repo.check(&["--base", "HEAD", "--fail"], 1)["changes"][0]["kind"],
        "added"
    );
    repo.git(&["rm", "-q", FILE]);
    let report = repo.check(&["--base", "HEAD", "--fail"], 0);
    assert_eq!(report["changes"][0]["kind"], "moved");
    let staged = repo.check(&["--staged", "--fail"], 0);
    assert_eq!(staged["changes"][0]["kind"], "removed");
    assert_eq!(
        Path::new(staged["changes"][0]["before"]["path"].as_str().unwrap()),
        Path::new(FILE)
    );
}

#[test]
fn invalid_base_and_missing_commits_are_incomplete() {
    let repo = Repo::new("broken(");
    repo.write(FILE, NESTED);
    let report = repo.check(&["--base", "HEAD", "--fail"], 2);
    assert!(report["errors"][0].as_str().unwrap().starts_with("base "));
    assert_eq!(report["changes"], serde_json::json!([]));
    repo.check(&["--base", "no-such-reference"], 2);
}

#[test]
fn legacy_complexity_and_no_r_changes_are_quiet() {
    let repo = Repo::new(NESTED);
    repo.write("notes.md", "text");
    assert_eq!(repo.check(&["--base", "HEAD"], 0)["files_changed"], 0);
    repo.write(FILE, &format!("# comment\n{NESTED}"));
    let report = repo.check(&["--base", "HEAD", "--fail"], 0);
    assert_eq!(report["changes"][0]["kind"], "unchanged");
}

#[test]
fn newly_introduced_wrappers_resolve_unchanged_files_and_snapshot_exports() {
    let repo = Repo::new("target <- function(x) x+1\nold <- function(x) target(x)");
    repo.write("NAMESPACE", "export(target)");
    repo.commit();
    repo.write("R/new.R", "wrapper <- function(x) target(x)");
    let local = repo.check(&["--base", "HEAD", "--fail"], 0);
    assert_eq!(local["forwarding"].as_array().unwrap().len(), 1);
    repo.git(&["add", "R/new.R"]);
    repo.write("NAMESPACE", "export(target,wrapper)");
    let report = repo.check(&["R", "--staged", "--fail"], 0);
    assert_eq!(report["forwarding"][0]["chain"][0]["name"], "wrapper");
    let local = repo.check(&["--base", "HEAD"], 0);
    assert_eq!(local["forwarding"], serde_json::json!([]));
    repo.commit();
    repo.write("NAMESPACE", "export(target)");
    repo.commit();
    repo.write("NAMESPACE", "broken(");
    let report = repo.check(&["--base", "HEAD^", "--head", "HEAD"], 0);
    assert_eq!(report["files_changed"], 0);
    assert_eq!(report["forwarding"][0]["chain"][0]["name"], "wrapper");
    repo.check(&["--base", "HEAD"], 2);
}

#[test]
fn scripts_get_standard_notes_without_combining_unrelated_directories() {
    let repo = Repo::new(FLAT);
    repo.write("data.R", "cost <- function(x) x+1");
    repo.write("R/unrelated.R", "cost <- function(x) x+2");
    repo.commit();
    repo.write("summary.R", "total <- function(x) cost(x)");
    let report = repo.check(&["summary.R", "--base", "HEAD", "--fail"], 0);
    assert_eq!(report["forwarding"][0]["chain"][1]["path"], "data.R");
    assert_eq!(
        repo.check(&["R", "--base", "HEAD"], 0)["forwarding"],
        serde_json::json!([])
    );
}
