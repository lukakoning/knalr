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
fn staged_modify2_formula_keeps_the_callback_at_the_limit() {
    let source = |mapper: &str| {
        format!(
            "f <- function(xs) if(length(xs)) purrr::modify2(xs, xs,
            {mapper} if(.x>1) if(.y>1) if(.x>2) if(.y>2) if(.x!=4) .x)"
        )
    };
    let repo = Repo::new(&source(r"\(.x,.y)"));
    repo.write(FILE, &source("~"));
    repo.git(&["add", FILE]);
    let report = configured(repo.0.path(), &["--staged", "--explain"], 0);
    assert_eq!(report["max_complexity"], 15);
    let changes = report["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2);
    for (change, score) in changes.iter().zip([1, 15]) {
        assert_eq!(change["before"]["score"], score);
        assert_eq!(change["after"]["score"], score);
    }
}

#[test]
fn advisory_comparisons_ignore_line_shifts_and_only_report_growth() {
    let source = "f <- function() { if(a) x <- 1; if(x) x <- 2; if(x) act() }";
    let repo = Repo::new(source);
    let check = |code: &str| {
        repo.write(FILE, code);
        configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0)
    };
    for body in [
        format!("# shifted\n{source}"),
        source.replace("if(x) act()", "if(x) other()"),
        source.replace("if(x) x <- 2;", ""),
    ] {
        assert_eq!(check(&body)["changes"], serde_json::json!([]));
    }
    let grown = source.replace("if(x) act()", "if(x) x <- 3; if(x) act()");
    let report = check(&grown);
    assert_eq!(report["regressions"], 0);
    let after = &report["changes"][0]["after"];
    assert_eq!(after["advisories"][0]["tests"].as_array().unwrap().len(), 4);
    assert_eq!(
        configured(repo.0.path(), &["--base", "HEAD"], 0)["changes"],
        serde_json::json!([])
    );
    repo.write("cases.R", "case_when(TRUE ~ 1, x ~ 2)");
    repo.git(&["add", "-A"]);
    let staged = configured(repo.0.path(), &["--staged", "--advisories"], 0);
    assert_eq!(staged["changes"].as_array().unwrap().len(), 2);
    let strict = configured(
        repo.0.path(),
        &["--staged", "--advisories", "--max-complexity=3"],
        1,
    );
    assert_eq!(strict["regressions"], 1);
}

#[test]
fn mixed_dependency_chains_only_report_growth() {
    let source = "f <- function() { if(a) x <- 1; if(x) y <- 2; if(y) act() }";
    let repo = Repo::new(source);
    let check = |code: &str| {
        repo.write(FILE, code);
        configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0)
    };
    for edit in [
        format!("# shifted\n{source}"),
        source.replace('y', "z"),
        source.replace("if(x) y <- 2;", ""),
    ] {
        assert_eq!(check(&edit)["changes"], serde_json::json!([]));
    }
    let grown = source.replace("if(y) act()", "if(y) z <- 3; if(z) act()");
    let report = check(&grown);
    assert_eq!(report["regressions"], 0);
    let note = &report["changes"][0]["after"]["advisories"][0];
    assert_eq!(note["kind"], "dependency_chain");
    assert_eq!(note["links"].as_array().unwrap().len(), 3);
}

#[test]
fn covered_cases_highlight_the_new_condition_across_edits() {
    let repo = Repo::new("f <- function(x) case_when(x > 10 ~ 1, x > 20 ~ 2)");
    let check = |rows: &str| {
        repo.write(
            FILE,
            &format!("# shifted\nf <- function(x) case_when(\n  x > 10 ~ 1,\n{rows})"),
        );
        configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0)
    };
    assert_eq!(check("  x>20 ~ 3")["changes"], serde_json::json!([]));
    for (rows, line) in [
        ("  x>20 ~ 3,  # changed result\n  x > 30 ~ 4", 5),
        ("  x > 30 ~ 4,\n  x>20 ~ 3", 4),
    ] {
        let report = check(rows);
        assert_eq!(report["regressions"], 0);
        let note = &report["changes"][0]["after"]["advisories"][0];
        assert_eq!(
            note,
            &serde_json::json!({
                "kind": "covered_cases", "count": 2,
                "at": {"line": line, "column": 5}, "related_at": {"line": 3, "column": 5}
            })
        );
    }
    // Neither duplicate is identifiable as the added row.
    let report = check("  x>20 ~ 2,\n  x > 20 ~ 4");
    let note = &report["changes"][0]["after"]["advisories"][0];
    assert_eq!(
        note,
        &serde_json::json!({"kind": "covered_cases", "count": 2})
    );
}

#[test]
fn new_interactions_in_legacy_code_are_visible_without_failing_ci() {
    let source = "f <- function(x) {
  if(is.na(x)) return(0)
  if(a) if(b) if(c) if(d) if(e) if(strict) return(1)
  case_when(x > 10 ~ 1, .default = 0)
}";
    let repo = Repo::new(source);
    let check = |code: &str| {
        repo.write(FILE, code);
        configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0)
    };
    assert_eq!(
        check(&format!("# shift\n{source}"))["changes"],
        serde_json::json!([])
    );
    let edited = source.replace(".default", "x > 20 ~ 2, .default");
    for (code, score) in [
        (edited.clone(), 22),
        (edited.replace("if(strict) ", ""), 16),
    ] {
        let report = check(&code);
        assert_eq!(report["regressions"], 0);
        let change = &report["changes"][0];
        assert_eq!(change["regression"], false);
        assert_eq!(change["after"]["score"], score);
        let notes = change["after"]["advisories"].as_array().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["kind"], "covered_cases");
        assert_eq!(
            configured(repo.0.path(), &["--base", "HEAD"], 0)["changes"],
            serde_json::json!([])
        );
    }
}

#[test]
fn git_reports_the_first_join_feeding_a_total_without_changing_the_score() {
    let src = "f <- function(x,y) x |>\n  left_join(y, by='id') |>\n  select(amount)";
    let repo = Repo::new(src);
    let edited = format!("{src} |>\n  summarise(total=sum(amount))");
    repo.write(FILE, &edited);
    let report = configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0);
    assert_eq!(report["regressions"], 0);
    let after = &report["changes"][0]["after"];
    assert_eq!(after["score"], 0);
    assert_eq!(
        after["advisories"][0],
        serde_json::json!({
            "kind": "join_aggregate", "at": {"line": 4, "column": 3},
            "related_at": {"line": 2, "column": 3}
        })
    );
    repo.commit();
    repo.write(FILE, &format!("\n{edited}"));
    let shifted = configured(repo.0.path(), &["--base", "HEAD", "--advisories"], 0);
    assert_eq!(shifted["changes"], serde_json::json!([]));
}

#[test]
fn staged_rows_after_true_match_conditions_without_exposing_source() {
    let repo = Repo::new("f <- function(x) case_when(TRUE ~ 1, check(x) ~ 2)");
    repo.write(
        FILE,
        "f <- function(x) case_when(TRUE ~ 1, check( x ) ~ 3,\n  secret_name(x) ~ 4)",
    );
    repo.git(&["add", "-A"]);
    let report = configured(repo.0.path(), &["--staged", "--advisories"], 0);
    let note = &report["changes"][0]["after"]["advisories"][0];
    assert_eq!(note["at"]["line"], 2);
    assert_eq!(note["related_at"]["line"], 1);
    assert!(!report.to_string().contains("secret_name"));
}

#[test]
fn expanded_reviews_include_advisory_scripts_without_changing_enforcement() {
    let repo = Repo::new("x <- group_by(df, zone)");
    repo.write(FILE, "x <- group_by(df, zone) |> left_join(z, by = 'id')");
    assert_eq!(
        repo.check(&["--base", "HEAD", "--fail"], 0)["changes"],
        serde_json::json!([])
    );
    for flag in ["--summary", "--explain"] {
        let report = repo.check(&["--base", "HEAD", flag, "--fail"], 0);
        let changes = report["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0]["kind"], "modified");
        assert_eq!(changes[0]["after"]["observations"][1]["kind"], "join");
    }
}

#[test]
fn advisory_chunks_do_not_obscure_a_scored_sibling() {
    let repo = Repo::new(FLAT);
    repo.write(
        "x.qmd",
        "```{r}\nif (a) 1\n```\n\n```{r}\ngroup_by(x, y)\n```",
    );
    repo.commit();
    repo.write(
        "x.qmd",
        "```{r}\nleft_join(a, b)\n```\n\n```{r}\nif (a) if (b) 1\n```",
    );
    for mode in [vec![], vec!["--explain"], vec!["--summary"]] {
        let mut args = vec!["--base", "HEAD", "--fail"];
        args.extend(mode);
        let report = repo.check(&args, 1);
        assert_eq!(report["regressions"], 1);
        assert!(
            report["changes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["kind"] == "increased" && c["regression"] == true)
        );
    }
}

#[test]
fn staged_analysis_ignores_a_repaired_worktree() {
    let repo = Repo::new(FLAT);
    repo.write(FILE, NESTED);
    repo.git(&["add", FILE]);
    repo.write(FILE, FLAT);
    let result = repo.check(&["R", "--staged", "--fail"], 1);
    assert_eq!(result["schema_version"], 2);
    assert_eq!(result["changes"][0]["after"]["max_depth"], 2);
    assert!(
        result["changes"][0]["after"]["suggestion"]
            .as_str()
            .unwrap()
            .contains("early return")
    );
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
    let output = Command::new(env!("CARGO_BIN_EXE_knalr"))
        .current_dir(repo.0.path())
        .args(["check", "--staged", "--max-complexity", "1"])
        .output()
        .unwrap();
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(
        report.contains("if inside if at 1:22  [unmatched]"),
        "{report}"
    );
    assert_eq!(
        report
            .matches("| check <- function(x) if (x) if (y) 1")
            .count(),
        1
    );
    assert!(!report.contains("invalid("));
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
    let report = repo.check(&["--base", "HEAD", "--fail", "--explain"], 0);
    assert_eq!(report["changes"][0]["kind"], "moved");
    let staged = repo.check(&["--staged", "--fail", "--explain"], 0);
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
    assert_eq!(report["head_findings"][0]["score"], 3);
    assert_eq!(report["regressions"], 0);
    repo.write(FILE, "f <- function(x) if(x) if(y) if(z) if(w) 1");
    for (flag, len) in [("--summary", 0), ("--explain", 4)] {
        let data = repo.check(&["--base", "HEAD", flag], 2);
        let head = &data["head_findings"][0];
        assert_eq!(head["contribution_count"], 4);
        assert_eq!(head["contributions"].as_array().unwrap().len(), len);
    }
    repo.check(&["--base", "no-such-reference"], 2);
}

#[test]
fn legacy_complexity_and_no_r_changes_are_quiet() {
    let repo = Repo::new(NESTED);
    repo.write("notes.md", "text");
    assert_eq!(repo.check(&["--base", "HEAD"], 0)["files_changed"], 0);
    repo.write(FILE, &format!("# comment\n{NESTED}"));
    let report = repo.check(&["--base", "HEAD", "--fail", "--explain"], 0);
    assert_eq!(
        repo.check(&["--base", "HEAD", "--fail"], 0)["changes"],
        serde_json::json!([])
    );
    assert_eq!(report["changes"][0]["kind"], "unchanged");
}

#[test]
fn reviews_do_not_need_a_package_index() {
    let repo = Repo::new(FLAT);
    repo.write("NAMESPACE", "broken(");
    repo.write(FILE, NESTED);
    let report = repo.check(&["--base", "HEAD", "--fail"], 1);
    assert_eq!(report["regressions"], 1);
    assert!(report.get("forwarding").is_none());
}

#[test]
fn callback_regression_reaches_the_gate_with_a_second_lapply_in_scope() {
    let repo = Repo::new("lapply(xs, function(x) if (x) 1)\nlapply(ys, function(x) 1)");
    repo.write(FILE,"lapply(xs, function(x) if (a) if (b) if (c) if (d) if (e) if (f) 1)\nlapply(ys, function(x) 1)");
    let report = repo.check(&["--base", "HEAD", "--fail"], 1);
    assert_eq!(report["regressions"], 1);
    assert_eq!(report["changes"][0]["before"]["score"], 1);
    assert_eq!(report["changes"][0]["after"]["score"], 21);
}

#[test]
fn labeled_chunks_follow_prose_edits_and_reordering_in_git() {
    let repo = Repo::new(FLAT);
    let doc = "analysis.QmD";
    repo.write(
        doc,
        "Intro\n```{r setup}\nif (x) y\n```\n```{r}\n#| label: fit\nif (y) z\n```\n",
    );
    repo.commit();
    repo.write(doc, "New intro\nMore text\n```{r}\n#| label: fit\nif (y) z\n```\n```{r setup}\nif (x) if (a) y\n```");
    repo.git(&["add", doc]);
    repo.write(doc, "Broken\n```{r}\n}\n```");
    let r = repo.check(&["--staged", "--fail"], 1);
    assert_eq!(r["regressions"], 1);
    let change = &r["changes"][0];
    assert_eq!(change["kind"], "increased");
    assert_eq!(change["before"]["name"], "<chunk setup>");
    assert_eq!(change["before"]["at"]["line"], 3);
    assert_eq!(change["after"]["at"]["line"], 8);
    assert_eq!(change["largest_new_contribution"]["at"]["line"], 8);
    let bad = repo.check(&["--base", "HEAD"], 2);
    assert!(
        bad["errors"][0]
            .as_str()
            .unwrap()
            .contains("analysis.QmD:3:")
    );
    assert_eq!(bad["regressions"], 0);
}

#[test]
fn untracked_rmarkdown_and_changed_functions_use_the_same_limit_as_scripts() {
    let repo = Repo::new(FLAT);
    repo.write(
        "notes.Rmd",
        &format!("# Report\n\n```{{r model}}\n{NESTED}```"),
    );
    let added = repo.check(&["--base", "HEAD", "--fail"], 1);
    assert_eq!(added["changes"][0]["after"]["name"], "check");
    assert_eq!(added["changes"][0]["after"]["at"]["line"], 4);
    repo.commit();
    repo.write(
        "notes.Rmd",
        &format!("Other text\n```{{r model}}\n{NESTED}```"),
    );
    let same = repo.check(&["--base", "HEAD", "--fail"], 0);
    assert_eq!(same["regressions"], 0);
}

fn configured(dir: &Path, args: &[&str], code: i32) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_knalr"))
        .current_dir(dir)
        .args(["check", "--format=json", "--fail"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn each_limit_can_select_just_its_own_unit_in_scans_and_reviews() {
    let repo = Repo::new("x <- 1");
    let source = r#"
        if (x) 1
        f <- function(x) if (x) 1
        purrr::detect_index(xs, ~ if (.x) TRUE)
        shiny::observe({ if (x) 1 })
        testthat::test_that("a", { if (x) 1 })
        methods::setMethod("f", "X", function(x) if (x) 1)
    "#;
    for unit in [
        "script", "chunk", "function", "callback", "shiny", "test", "method",
    ] {
        repo.write(
            "knalr.toml",
            &format!("max-complexity = 1\n[limits]\n{unit} = 0"),
        );
        repo.commit();
        repo.write(FILE, source);
        repo.write("report.qmd", "```{r}\nif (x) 1\n```");
        let scan = configured(repo.0.path(), &[], 1);
        assert_eq!(scan["above_limit"], 1, "{unit}");
        assert_eq!(scan["files"][0]["regions"][0]["unit"], unit);
        let review = configured(repo.0.path(), &["--base=HEAD"], 1);
        assert_eq!(review["regressions"], 1, "{unit}");
        assert_eq!(review["changes"][0]["after"]["unit"], unit);
        repo.write(FILE, "x <- 1");
        fs::remove_file(repo.0.path().join("report.qmd")).unwrap();
    }
}

#[test]
fn short_git_reports_keep_the_largest_change_even_with_a_single_highlight() {
    let repo = Repo::new("f <- function(x) { if (x) if (y) 1 }");
    repo.write(
        "knalr.toml",
        "max-complexity=1\n[report]\nhighlights=1\nsuggestions=false",
    );
    repo.commit();
    repo.write(
        FILE,
        "f <- function(x) { if (x) if (y) 1; ifelse(a, b, c) }",
    );
    repo.write("knalr.toml", "[report]\nhighlights=4");
    let result = configured(repo.0.path(), &["--base=HEAD"], 1);
    let after = &result["changes"][0]["after"];
    assert_eq!(after["contributions"].as_array().unwrap().len(), 1);
    assert_eq!(after["contributions"][0]["kind"], "ifelse");
    assert!(after.get("suggestion").is_none());
}

#[test]
fn weights_apply_to_both_snapshots_even_with_a_uniform_limit_and_edited_config() {
    let repo = Repo::new("f <- function() {\n  if (y) 1\n}");
    repo.write(
        "knalr.toml",
        "[limits]\nfunction = 5\n[weights]\nif = {base=3,nesting=4}",
    );
    repo.commit();
    repo.write(FILE, "f <- function() {\n  if (x) {\n    if (y) 1\n  }\n}");
    repo.write("knalr.toml", "[weights]\nif = 0");
    repo.git(&["add", "-A"]);
    for args in [vec!["--staged"], vec!["--base=HEAD", "--max-complexity=9"]] {
        let report = configured(repo.0.path(), &args, 1);
        assert_eq!(report["weights"]["if"]["nesting"], 4);
        let c = &report["changes"][0];
        assert_eq!(c["before"]["score"], 3);
        assert_eq!(c["after"]["score"], 10);
        assert_eq!(c["largest_new_contribution"]["previous_points"], 3);
        assert_eq!(c["largest_new_contribution"]["points"], 7);
    }
    let report = configured(repo.0.path(), &["--staged", "--max-complexity=10"], 0);
    assert_eq!(report["regressions"], 0);
    assert_eq!(report["weights"]["if"]["base"], 3);
}

#[test]
fn reviews_use_the_committed_unit_limits_for_added_and_increased_scores() {
    let repo = Repo::new(FLAT);
    repo.write("knalr.toml", "[limits]\nfunction = 2\ncallback = 0");
    repo.commit();
    repo.write(
        FILE,
        &format!("{NESTED}if (x) 1\nlapply(x, function(y) if (y) 1)\n"),
    );
    repo.write("knalr.toml", "[limits]\nfunction = 99\ncallback = 99");
    repo.git(&["add", "-A"]);
    let root = repo.0.path();
    let report = configured(root, &["--staged"], 1);
    assert_eq!(report["max_complexity"], 15);
    assert_eq!(report["limits"]["function"], 2);
    assert_eq!(report["regressions"], 2);
    assert_eq!(report["changes"][0]["after"]["unit"], "function");
    assert_eq!(report["changes"][1]["after"]["unit"], "callback");
    let uniform = configured(root, &["--staged", "--max-complexity=3"], 0);
    assert!(uniform.get("limits").is_none());
    assert_eq!(uniform["regressions"], 0);
}

#[test]
fn include_and_exclude_use_the_base_for_tracked_and_untracked_files() {
    let repo = Repo::new(FLAT);
    repo.write("knalr.toml", "include = ['R/*.R']\nexclude = ['R/skip.R']");
    repo.write("ignored.R", "invalid(");
    repo.write("R/skip.R", "invalid(");
    repo.commit();
    repo.write(FILE, NESTED);
    repo.write("ignored.R", "invalid_again(");
    repo.write("R/skip.R", "invalid_again(");
    repo.write("R/new.R", FLAT);
    repo.write("other.R", "invalid(");
    repo.write("knalr.toml", "include = ['other.R']");
    let report = configured(repo.0.path(), &["--base=HEAD"], 0);
    assert_eq!(report["files_changed"], 2);
    repo.git(&["add", "-A"]);
    assert_eq!(
        configured(repo.0.path(), &["--staged"], 0)["files_changed"],
        2
    );
    repo.commit();
    let review = configured(repo.0.path(), &["--base=HEAD^", "--head=HEAD"], 0);
    assert_eq!(review["files_changed"], 2);
}

#[test]
fn review_uses_committed_policy_and_skips_excluded_blobs_on_both_sides() {
    let repo = Repo::new(FLAT);
    repo.write(
        "knalr.toml",
        "max-complexity = 1\nexclude = ['R/generated.R']",
    );
    repo.write("R/generated.R", "invalid(");
    repo.commit();
    repo.write(FILE, NESTED);
    repo.write("R/generated.R", "still_invalid(");
    repo.write("knalr.toml", "max-complexity = 500\nexclude = ['R/']");
    repo.git(&["add", "-A"]);
    let root = repo.0.path();
    for args in [&["--staged"][..], &["--base=HEAD"][..]] {
        let result = configured(root, args, 1);
        assert_eq!(result["max_complexity"], 1);
        assert_eq!(result["files_changed"], 1);
        assert_eq!(result["regressions"], 1);
    }
    repo.commit();
    configured(root, &["--base=HEAD^", "--head=HEAD"], 1);
    configured(
        root,
        &["--base=HEAD^", "--head=HEAD", "--max-complexity=3"],
        0,
    );
}

#[test]
fn nested_review_reads_the_latest_base_policy_even_if_the_merge_base_is_older() {
    let repo = Repo::new(FLAT);
    repo.write(FILE, NESTED);
    repo.commit();
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "--detach", "HEAD^"]);
    repo.write("knalr.toml", "max-complexity = 50");
    repo.write("R/knalr.toml", "max-complexity = 2");
    repo.commit();
    let path = repo.0.path().join("R");
    let result = configured(&path, &["--base", "HEAD", "--head", &head], 1);
    assert_eq!(result["max_complexity"], 2);
    repo.write("R/knalr.toml", "bad = true");
    repo.commit();
    let bad = configured(&path, &["--base", "HEAD", "--head", &head], 2);
    assert!(bad["errors"][0].as_str().unwrap().contains("knalr.toml"));
}

#[test]
fn excluded_links_do_not_break_git_review() {
    let repo = Repo::new(FLAT);
    repo.write("knalr.toml", "exclude = ['generated/']");
    repo.commit();
    // Stage a symbolic link without requiring symlink support on the host.
    let id = repo.git(&["rev-parse", &format!("HEAD:{FILE}")]);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "120000",
        &id,
        "generated/link.R",
    ]);
    let result = configured(repo.0.path(), &["--staged"], 0);
    assert_eq!(result["files_changed"], 0);
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "120000",
        &id,
        "link.R",
    ]);
    let result = configured(repo.0.path(), &["--staged"], 2);
    assert!(
        result["errors"][0]
            .as_str()
            .unwrap()
            .contains("non-regular")
    );
}

#[test]
fn piped_callback_crosses_the_default_gate() {
    let low = "function(x) if(x) if(x) if(x) if(x) if(x) 1";
    let old = format!("xs |> lapply({low})\nys |> lapply({low})");
    let repo = Repo::new(&old);
    repo.write(FILE, &old.replacen(" 1", " if(x) 1", 1));
    let report = configured(repo.0.path(), &["--base=HEAD"], 1);
    assert_eq!(report["changes"][0]["before"]["score"], 15);
    assert_eq!(report["changes"][0]["after"]["score"], 21);
}

#[test]
fn git_counts_chunk_coverage_per_side() {
    let repo = Repo::new(FLAT);
    repo.write("doc.qmd", "```{r,eval=FALSE}\n1\n```");
    repo.commit();
    repo.write("doc.qmd", "```{r,eval=flag}\n1\n```");
    let report = repo.check(&["--base", "HEAD"], 0);
    assert_eq!(report["base_chunks"]["skipped"], 1);
    assert_eq!(report["head_chunks"]["selected"], 1);
    assert_eq!(report["head_chunks"]["uncertain"], 1);
}
