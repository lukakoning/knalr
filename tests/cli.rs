use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn run(root: &Path, args: &[&str], status: i32) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_knalr"))
        .current_dir(root)
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(status), "{output:?}");
    output
}

#[test]
fn advisory_enforcement_and_equality() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("test.R"), "f <- function(x) if (x) 1").unwrap();
    let result = run(dir.path(), &["--max-complexity", "0", "--explain"], 0);
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("test.R:1:6  f  score 1"));
    assert!(text.contains("1:18  +1  if"));
    run(dir.path(), &["--max-complexity", "0", "--fail"], 1);
    run(dir.path(), &["--max-complexity", "1", "--fail"], 0);
}

#[test]
fn json_is_deterministic_and_threshold_independent() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("R")).unwrap();
    fs::write(root.join("R/a.r"), "f <- function(x) if (x) 1").unwrap();
    fs::write(root.join("b.R"), "g <- function() 42").unwrap();
    fs::write(root.join(".gitignore"), "ignored.R\n").unwrap();
    fs::write(root.join("ignored.R"), "if (").unwrap();
    fs::create_dir(root.join("renv")).unwrap();
    fs::write(root.join("renv/broken.R"), "if (").unwrap();
    let scan = |limit| {
        let out = run(
            root,
            &[".", "R/a.r", "--format", "json", "--max-complexity", limit],
            0,
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let report = scan("0");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["files"].as_array().unwrap().len(), 2);
    assert_eq!(report["above_limit"], 1);
    assert_eq!(report["files"], scan("15")["files"]);
    assert_eq!(report, scan("0"));
}

#[test]
fn incomplete_analysis_takes_precedence_and_preserves_successes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("good.R"), "if (ok) work()").unwrap();
    fs::write(root.join("bad.R"), "function(").unwrap();
    fs::write(root.join("invalid.r"), [0xff]).unwrap();
    let out = run(
        root,
        &[
            ".",
            "missing.R",
            "--format",
            "json",
            "--fail",
            "--max-complexity",
            "0",
        ],
        2,
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["errors"].as_array().unwrap().len(), 3);
    assert_eq!(report["files"].as_array().unwrap().len(), 1);
    assert_eq!(report["above_limit"], 1);
    assert!(out.stderr.is_empty());
}

#[test]
fn empty_directory_is_distinct_from_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    run(dir.path(), &[], 2);
    fs::write(dir.path().join("empty.r"), "").unwrap();
    run(dir.path(), &[], 0);
    run(dir.path(), &["--max-complexity", "-1"], 2);
}

#[test]
fn forwarding_is_package_scoped_and_advisory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("R")).unwrap();
    fs::write(
        root.join("R/wrappers.R"),
        "a <- function(x) b(x)\nb <- function(x) x+1",
    )
    .unwrap();
    let out = run(root, &["R/wrappers.R", "--fail"], 0);
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 argument passed unchanged"));
    fs::write(root.join("NAMESPACE"), "export(b)").unwrap();
    fs::write(root.join("outside.R"), "b <- function(x) x").unwrap();
    for path in [".", "R"] {
        let out = run(root, &[path, "--fail", "--format", "json"], 0);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["forwarding"][0]["rule"], "redundant-forwarder");
        assert_eq!(report["forwarding"][0]["chain"][0]["name"], "a");
    }
    fs::write(root.join("NAMESPACE"), "export(a)").unwrap();
    let out = run(root, &["R", "--format", "json"], 0);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["forwarding"], serde_json::json!([]));
}

#[test]
fn ordinary_scripts_find_chains_and_cross_file_calls_without_a_namespace() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("a.R"), "a <- function(x) b(x)").unwrap();
    fs::write(
        root.join("b.R"),
        "b <- function(x) c1(x)\nc1 <- function(x) x+1",
    )
    .unwrap();
    let text = String::from_utf8(run(root, &["--fail"], 0).stdout).unwrap();
    assert!(text.contains("a -> b -> c1  [forwarding-chain]"));
    assert!(text.contains("Could callers use c1() directly?"));
}
