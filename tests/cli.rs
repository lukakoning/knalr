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
    assert!(text.contains("test.R:1:6  f\n  Cognitive complexity 1"));
    assert!(text.contains("^^ +1  if"));
    run(dir.path(), &["--max-complexity", "0", "--fail"], 1);
    run(dir.path(), &["--max-complexity", "1", "--fail"], 0);
}

#[test]
fn advisories_highlight_interactions_without_changing_findings() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("notes.R"),
        "deep <- function() if(a) if(b) if(c) if(d) 1
chain <- function() {
  if(a) x <- 1
  if(x) x <- 2
  if(x) act()
}
server <- function() { v <- reactiveVal(); observe(v(1)); observe(v(2)) }
tables <- function() left_join(a, left_join(b, select(c, id)))
independent <- function() { if(a) x <- 1; if(b) y <- 2; if(c) act() }
separate <- function() { if(a) x <- 1; if(x) act(); if(b) x <- 2; if(x) act() }",
    )
    .unwrap();
    fs::write(
        dir.path().join("rows.qmd"),
        "```{r}\ncase_when(x>1 ~ 2, x>2 ~ 3)\n```",
    )
    .unwrap();
    let report = |args: &[&str], status| -> Value {
        serde_json::from_slice(&run(dir.path(), args, status).stdout).unwrap()
    };
    assert_eq!(
        report(&["--format=json"], 0)["files"],
        serde_json::json!([])
    );
    let notes = report(&["--advisories", "--format=json", "--fail"], 0);
    assert_eq!(notes["above_limit"], 0);
    let regions = notes["files"][0]["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 4);
    for (r, kind) in regions.iter().zip([
        "decision_depth",
        "dependent_tests",
        "shared_writers",
        "data_depth",
    ]) {
        assert_eq!(r["advisories"][0]["kind"], kind);
    }
    assert_eq!(regions[1]["advisories"][0]["tests"][2]["line"], 5);
    let cases = &notes["files"][1]["regions"][0];
    assert_eq!(cases["advisories"][0]["kind"], "covered_cases");
    assert_eq!(cases["advisories"][0]["at"]["line"], 2);
    let text = String::from_utf8(run(dir.path(), &["--advisories"], 0).stdout).unwrap();
    assert!(
        text.contains("Follow changes to x through the tests at 3:3, 4:3, 5:3."),
        "{text}"
    );
    assert!(text.contains("is covered by the condition at 2:"), "{text}");
    let stricter = report(
        &[
            "--advisories",
            "--max-complexity=9",
            "--format=json",
            "--fail",
        ],
        1,
    );
    assert_eq!(stricter["above_limit"], 1);
    let plain = report(&["--max-complexity=9", "--format=json", "--fail"], 1);
    assert_eq!(
        stricter["files"][0]["regions"][0],
        plain["files"][0]["regions"][0]
    );
    for mode in ["--summary", "--explain"] {
        run(dir.path(), &[mode, "--advisories"], 2);
    }
}

#[test]
fn dependency_chains_show_the_names_between_tests() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("chain.R"),
        "f <- function() {
  if(a) { x <- 1; obj$ok <- TRUE }
  if(x && obj$ok) y <- 2
  if(y) act()
}",
    )
    .unwrap();
    let json = run(dir.path(), &["--format=json", "--advisories", "--fail"], 0);
    let report: Value = serde_json::from_slice(&json.stdout).unwrap();
    let region = &report["files"][0]["regions"][0];
    assert_eq!(region["score"], 4);
    assert_eq!(
        region["advisories"],
        serde_json::json!([{
            "kind": "dependency_chain",
            "links": [
                {"from": {"line": 2, "column": 3}, "to": {"line": 3, "column": 3}, "names": ["obj$ok", "x"]},
                {"from": {"line": 3, "column": 3}, "to": {"line": 4, "column": 3}, "names": ["y"]}
            ]
        }])
    );
    let text = String::from_utf8(run(dir.path(), &["--advisories"], 0).stdout).unwrap();
    assert!(text.contains("2:3 -> 3:3 (obj$ok, x) -> 4:3 (y)"), "{text}");
}

#[test]
fn intentional_test_cases_remain_visible_in_explanations_only() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("cases.R"),
        "test_that('incompatible choices', expect_error(case_when(TRUE ~ 1, TRUE ~ 'x')))",
    )
    .unwrap();
    let short = run(dir.path(), &["--advisories", "--format=json"], 0);
    let report: Value = serde_json::from_slice(&short.stdout).unwrap();
    assert_eq!(report["files"], serde_json::json!([]));
    let text = String::from_utf8(run(dir.path(), &["--explain"], 0).stdout).unwrap();
    assert!(text.contains("follows TRUE"), "{text}");
}

#[test]
fn shared_state_is_visible_even_without_a_scored_script() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("app.R"),
        "v <- reactiveValues()\nobserve(v$x <- 1)\nobserve(v$x <- 2)\nrenderText(v$x)",
    )
    .unwrap();
    for (mode, expected) in [
        ("--summary", "shared v$x (writers 2, readers 1)"),
        (
            "--explain",
            "Units at 2:1, 3:1 write it. Read by code at 4:1.",
        ),
    ] {
        let text =
            String::from_utf8(run(dir.path(), &[mode, "--fail", "--max-complexity=0"], 0).stdout)
                .unwrap();
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn explain_links_covered_rows_even_in_a_zero_score_function() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("cases.R"),
        "f <- function(x) case_when(\n  10 < x ~ 1,\n  x > 20 ~ 2,\n  TRUE ~ 3,\n  x == 0 ~ 4\n)",
    )
    .unwrap();
    let text = String::from_utf8(
        run(
            dir.path(),
            &["--explain", "--fail", "--max-complexity=0"],
            0,
        )
        .stdout,
    )
    .unwrap();
    assert!(
        text.contains("threshold for x at 3:5 is covered by the earlier test at 2:6"),
        "{text}"
    );
    assert!(text.contains("row at 5:3 follows TRUE at 4:3"), "{text}");
}

#[test]
fn expanded_reviews_point_back_to_the_decision_that_can_change_a_test() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("x.qmd"),
        "```{r}\nif (a) x <- 1\nif (x) f()\n```",
    )
    .unwrap();
    let text = String::from_utf8(
        run(
            dir.path(),
            &["--explain", "--max-complexity=2", "--fail"],
            0,
        )
        .stdout,
    )
    .unwrap();
    assert!(
        text.contains("The if at 3:1 tests x, which the if at 2:1 may change."),
        "{text}"
    );
}

#[test]
fn expanded_modes_agree_on_observation_only_chunks_and_show_join_depth() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("x.qmd"),
        "```{r}\ngroup_by(df, zone)\n```\n\n```{r}\nleft_join(a, left_join(b, select(c, id)))\n```",
    )
    .unwrap();
    for mode in ["--summary", "--explain"] {
        let out = run(dir.path(), &[mode, "--format=json", "--fail"], 0);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let chunks = report["files"][0]["regions"].as_array().unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0]["observations"][0]["kind"], "grouping");
        assert_eq!(chunks[1]["transformation_depth"], 2);
        let text = String::from_utf8(run(dir.path(), &[mode], 0).stdout).unwrap();
        assert!(text.contains("grouping at 2"), "{text}");
        if mode == "--summary" {
            assert!(text.contains("data branches 2  data depth 2"), "{text}");
        }
    }
}

#[test]
fn data_transformations_are_descriptive_even_at_a_zero_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("x.R"),
        "left_join(x, count(y))\nf <- function() count(x)",
    )
    .unwrap();
    let normal = run(root, &["--max-complexity", "0", "--fail"], 0);
    assert!(
        !String::from_utf8(normal.stdout)
            .unwrap()
            .contains("Data transformations")
    );
    let output = run(root, &["--explain", "--format", "json"], 0);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let regions = &report["files"][0]["regions"];
    assert_eq!(regions[0]["name"], "<script>");
    assert_eq!(regions[0]["score"], 0);
    assert_eq!(regions[0]["transformation_branches"], 1);
    assert_eq!(regions[0]["transformation_depth"], 1);
    assert_eq!(regions[1]["transformation_branches"], 0);
    assert_eq!(regions[1]["transformation_depth"], 0);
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
            &[
                ".",
                "R/a.r",
                "--explain",
                "--format",
                "json",
                "--max-complexity",
                limit,
            ],
            0,
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let report = scan("0");
    assert_eq!(report["schema_version"], 2);
    assert_eq!(report["files"].as_array().unwrap().len(), 2);
    assert_eq!(report["above_limit"], 1);
    let mut files = report["files"].clone();
    for file in files.as_array_mut().unwrap() {
        for region in file["regions"].as_array_mut().unwrap() {
            region.as_object_mut().unwrap().remove("suggestion");
            region.as_object_mut().unwrap().remove("suggestion_at");
        }
    }
    assert_eq!(files, scan("15")["files"]);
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
fn plain_calls_are_quiet_and_do_not_need_package_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("R")).unwrap();
    fs::write(
        root.join("R/helpers.R"),
        "a <- function(x) b(x)\nb <- function(x) x+1",
    )
    .unwrap();
    fs::write(root.join("NAMESPACE"), "export(").unwrap();
    let out = run(root, &["R", "--fail", "--format", "json"], 0);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report.get("forwarding").is_none());
    assert_eq!(report["above_limit"], 0);
}

#[test]
fn default_report_explains_only_findings_and_caps_source_excerpts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let long = "é".repeat(130);
    let source = format!(
        "easy <- function() 1\nf <- function(x) {{\n{} 1 {} \n}}",
        format!("ifelse(x, # {long}\n").repeat(6),
        ", 0)".repeat(6)
    );
    fs::write(root.join("test.R"), source).unwrap();
    fs::write(root.join("other.R"), "plain <- function() 42").unwrap();
    let out = run(root, &["--fail"], 1);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("Cognitive complexity 21 exceeds the limit of 15  (9 lines, depth 6)"),
        "{text}"
    );
    assert!(text.contains("^^^^^^ +6  ifelse inside ifelse at 7:1"));
    assert_eq!(text.matches("| ifelse(x,").count(), 3);
    assert!(text.contains("6 base points + 15 nesting points = 21"));
    assert!(text.contains("3 more contributions add 6 points (use --explain)"));
    assert!(text.contains("case_when()"));
    assert!(!text.contains("easy"));
    assert!(!text.contains(&long));
    assert!(text.contains("Files scored: 2"));
    let out = run(root, &["--format", "json"], 0);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["files_scored"], 2);
    assert_eq!(report["files"].as_array().unwrap().len(), 1);
    let regions = report["files"][0]["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1);
    let region = &regions[0];
    assert_eq!(region["contribution_count"], 6);
    assert_eq!(region["contributions"].as_array().unwrap().len(), 3);
    assert_eq!(region["contributions"][0]["depth"], 5);
    assert!(region["contributions"][0].get("excerpt").is_none());
    assert!(region["suggestion"].as_str().unwrap().contains("case_when"));
    let all = run(root, &["--explain"], 0);
    let text = String::from_utf8(all.stdout).unwrap();
    assert!(text.contains("easy"));
    assert_eq!(text.matches("| ifelse(x,").count(), 6);
}

#[test]
fn fixed_costs_and_nesting_are_distinguishable_in_text() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("f.R"),
        "f <- function() for (x in xs) if(x && ok) act() else skip()",
    )
    .unwrap();
    let text = |args: &[&str]| String::from_utf8(run(dir.path(), args, 0).stdout).unwrap();
    let short = text(&["--max-complexity", "0"]);
    assert!(
        short.contains("4 base points + 1 nesting point = 5"),
        "{short}"
    );
    assert!(
        short.contains("1 more contribution adds 1 point"),
        "{short}"
    );
    let full = text(&["--explain"]);
    assert!(full.contains("(1 + 1 for nesting)"));
    assert_eq!(full.matches("(fixed)").count(), 2);
}

#[test]
fn tips_keep_their_source_in_the_three_highlights() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("f.R"),
        "f <- function() {\nif(a) x\nif(b) y\nif(c) z\nifelse(d, 1, 0)\n}",
    )
    .unwrap();
    for mode in [vec![], vec!["--explain"]] {
        let mut args = vec!["--format=json", "--max-complexity=0"];
        args.extend(mode);
        let result = run(dir.path(), &args, 0);
        let json: Value = serde_json::from_slice(&result.stdout).unwrap();
        let r = &json["files"][0]["regions"][0];
        assert_eq!(r["suggestion_at"]["line"], 5);
        assert!(
            r["contributions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["at"] == r["suggestion_at"])
        );
    }
}

#[test]
fn tips_require_evidence_and_callbacks_retain_context() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let report = |source| {
        fs::write(root.join("f.R"), source).unwrap();
        let out = run(root, &["--format", "json", "--max-complexity", "0"], 0);
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["files"][0]["regions"][0].clone()
    };
    for source in [
        "f <- function() if (x) { label <- if (y) a else b; show(label) }",
        "f <- function() { if (x) { if(y) work() }; finalize() }",
        "f <- function() if (x) tryCatch(go(), error = recover)",
        "f <- function() for (i in ix) out[[i]] <- interpolate(i)",
        "f <- function() for (x in xs) { total <- total + x; log(x) }",
        "f <- function() for (x in xs) y <- z + x",
        "f <- function() while (active) flush()",
        "f <- function() for(x in xs) if(x) next",
        "f <- function() while(x) if(x) { log(x); break }",
        "f <- function() for(x in xs) if(x) { log(x); return(x) }",
        "f <- function() for(x in xs) y <- if(x) { log(x); value(x) }",
        "f <- function() for(x in xs) { if(x) { log(x); work(x) }; finish() }",
        "f <- function() for(x in xs) if(x) { log(x); work(x) } else fallback()",
    ] {
        assert!(report(source).get("suggestion").is_none(), "{source}");
    }
    let sum = report("f <- function() for (x in xs) { total <- total + x }");
    assert!(sum["suggestion"].as_str().unwrap().contains("sum()"));
    let guard = report("f <- function() { if (x) { if(y) work() } }");
    let skip = report("f <- function() for(x in xs) { if(valid(x)) { log(x); work(x) } }");
    assert!(skip["suggestion"].as_str().unwrap().contains("next"));
    assert!(
        guard["suggestion"]
            .as_str()
            .unwrap()
            .contains("early return")
    );
    let handlers = report("f <- function() tryCatch(go(), error=err, warning=warn)");
    assert!(
        handlers["suggestion"]
            .as_str()
            .unwrap()
            .contains("handlers")
    );
    let callback =
        report("server <- function() self$onBookmark(function(state) if (x) if(y) work())");
    assert_eq!(callback["enclosing_name"], "server");
    assert_eq!(callback["callback"], "self$onBookmark");
    assert_eq!(callback["contributions"][0]["parent_at"]["line"], 1);
}

#[test]
fn report_groups_same_line_points_and_aligns_unicode() {
    let dir = tempfile::tempdir().unwrap();
    let source =
        "server <- function() {\n  lapply(xs, function(x) {\n\t'界'; if (x && y) z\n  })\n}";
    fs::write(dir.path().join("f.R"), source).unwrap();
    let out = run(dir.path(), &["--max-complexity", "0"], 0);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("lapply callback in server (line 1)"),
        "{text}"
    );
    assert_eq!(text.matches("'界'").count(), 1);
    assert!(text.contains("|       ^^ +1  if"), "{text}");
    assert!(text.contains("|             ^^ +1  &&"), "{text}");
}

#[test]
fn rmarkdown_and_quarto_score_independent_chunks_at_document_positions() {
    let dir = tempfile::tempdir().unwrap();
    let rmd = r#"---
title: "Example"
---
Inline `r if(x) y`.
```{r setup, include=FALSE}
if (x) y
```
```{r, label='later', fig.cap="a, eval=FALSE, b"}
if (a) if (b) x
```
```{r, eval = FALSE}
> output
```
```r
not R(
```
````markdown
```{r}
not R(
```
````
"#;
    let qmd = r#"# Results
```{python}
def foo():
```
~~~{r}
#| label: fit
if (ok) fit()
model <- function(x) if (x) if (y) 1
~~~
```{r}
#| eval: false
step_{X}(data)
```
"#;
    fs::write(
        dir.path().join("a.Rmd"),
        format!("\u{feff}{}", rmd.replace('\n', "\r\n")),
    )
    .unwrap();
    fs::write(dir.path().join("b.QMD"), qmd).unwrap();
    fs::write(dir.path().join("notes.qmd"), "No R code").unwrap();
    let result = run(
        dir.path(),
        &[
            "--explain",
            "--format",
            "json",
            "--max-complexity",
            "2",
            "--fail",
        ],
        1,
    );
    let json: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["files_scored"], 2);
    assert_eq!(json["above_limit"], 2);
    let a = &json["files"][0]["regions"];
    assert_eq!(a[0]["name"], "<chunk setup>");
    assert_eq!(a[0]["at"]["line"], 6);
    assert_eq!(a[0]["score"], 1);
    assert_eq!(a[1]["name"], "<chunk later>");
    assert_eq!(a[1]["score"], 3);
    assert_eq!(a[1]["contributions"][1]["parent_at"]["line"], 9);
    let b = &json["files"][1]["regions"];
    assert_eq!(b[0]["name"], "<chunk fit>");
    assert_eq!(b[0]["contributions"][0]["at"]["line"], 7);
    assert_eq!(b[1]["name"], "model");
    assert_eq!(b[1]["at"]["line"], 8);
    assert_eq!(b[1]["lines"], 1);
    let result = run(dir.path(), &["a.Rmd", "--explain"], 0);
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("9 | if (a) if (b) x")
    );
}

#[test]
fn chunks_preserve_quoted_columns_and_do_not_complete_one_anothers_syntax() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.qmd");
    fs::write(&file, "> ```{r}\n> if (a) x\n> ```\n").unwrap();
    let out = run(dir.path(), &["--format", "json", "--explain"], 0);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        json["files"][0]["regions"][0]["contributions"][0]["at"]["column"],
        3
    );
    for (source, line) in [
        ("Intro\n```{r}\nif (x) {\n```\n```{r}\n}\n```", 4),
        ("Intro\n```{r}\nif (x) 1\n", 2),
        ("Intro\n```{r}\nif (a) 1\n```\n```{r}\n}\n```", 6),
    ] {
        fs::write(&file, source).unwrap();
        let out = run(dir.path(), &["--format", "json", "--explain"], 2);
        let json: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["errors"][0]["at"]["line"], line, "{json}");
        assert_eq!(json["files_scored"], 0);
    }
}

#[test]
fn project_settings_apply_to_files_directories_and_overrides() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pkg/R/generated")).unwrap();
    fs::write(root.join("knalr.toml"), "max-complexity = 50").unwrap();
    fs::write(
        root.join("pkg/knalr.toml"),
        "max-complexity = 1\nexclude = ['R/generated/', '*.qmd']",
    )
    .unwrap();
    fs::write(
        root.join("pkg/R/score.R"),
        "f <- function(x) if (x) if (y) 1",
    )
    .unwrap();
    fs::write(root.join("pkg/R/generated/broken.R"), "invalid(").unwrap();
    fs::write(
        root.join("pkg/R/draft.qmd"),
        "\x60\x60\x60{r}\ninvalid(\n\x60\x60\x60",
    )
    .unwrap();
    for target in ["pkg", "pkg/R", "pkg/R/score.R"] {
        let out = run(root, &[target, "--format=json", "--fail"], 1);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["max_complexity"], 1);
        assert_eq!(report["files_scored"], 1);
        assert_eq!(report["above_limit"], 1);
    }
    run(root, &["pkg/R", "--max-complexity", "3", "--fail"], 0);
    run(&root.join("pkg/R"), &["--fail"], 1);
    fs::create_dir(root.join("pkg/R/.git")).unwrap();
    run(&root.join("pkg/R"), &["score.R", "--fail"], 0);
}

#[test]
fn excluding_all_sources_is_a_successful_empty_check() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("knalr.toml"), "exclude = ['generated/']").unwrap();
    fs::create_dir(root.join("generated")).unwrap();
    fs::write(root.join("generated/broken.R"), "invalid(").unwrap();
    for target in [".", "generated", "generated/broken.R"] {
        let out = run(root, &[target, "--format=json", "--fail"], 0);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["files_scored"], 0);
        assert_eq!(report["above_limit"], 0);
        assert_eq!(report["errors"], serde_json::json!([]));
    }
}

#[test]
fn each_unit_has_its_own_limit_and_only_scores_above_it_fail() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("units.R"),
        r#"
if (x) 1
f <- function(x) if (x) 1
lapply(x, FUN = (function(x) if (x) 1))
purrr::map(x, ~ if (.x) 1)
shiny::observe({ if (x) 1 })
testthat::test_that("a", { if (x) 1 })
methods::setMethod("f", "X", function(x) if (x) 1)
R6::R6Class("A", public = list(f = function(x) if (x) 1))
S7::method(f, X) <- function(x) if (x) 1
list(f = function(x) if (x) 1)
print.widget <- function(x) if (x) 1
across(x, list(f = function(x) if (x) 1))
"#,
    )
    .unwrap();
    fs::write(root.join("report.qmd"), "```{r}\nif (x) 1\n```\n").unwrap();
    fs::write(
        root.join("knalr.toml"),
        r#"
max-complexity = 0
[limits]
script = 1
callback = 0
shiny = 1
test = 0
method = 1
chunk = 0
"#,
    )
    .unwrap();
    let out = run(root, &["--explain", "--fail", "--format=json"], 1);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["max_complexity"], 0);
    assert_eq!(report["limits"]["script"], 1);
    assert_eq!(report["above_limit"], 8);
    let mut units = Vec::new();
    for file in report["files"].as_array().unwrap() {
        for region in file["regions"].as_array().unwrap() {
            assert_eq!(region["score"], 1);
            units.push(region["unit"].as_str().unwrap());
        }
    }
    units.sort_unstable();
    assert_eq!(
        units,
        [
            "callback", "callback", "callback", "chunk", "function", "function", "function",
            "method", "method", "method", "script", "shiny", "test"
        ]
    );
    let text = String::from_utf8(run(root, &[], 0).stdout).unwrap();
    assert!(text.contains("[Callback limit 0]"));
    assert!(text.contains("Above limit: 8"));
    assert!(!text.contains("[Script"));
    run(root, &["--max-complexity=1", "--fail"], 0);
}

#[test]
fn include_filters_explicit_recursive_and_virtual_files_relative_to_the_policy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("pkg/R/deep")).unwrap();
    fs::create_dir(root.join("pkg/reports")).unwrap();
    fs::write(
        root.join("pkg/knalr.toml"),
        "include = ['R/**/keep*.R', 'reports/']\nexclude = ['keep-old.R']",
    )
    .unwrap();
    fs::write(root.join("pkg/R/deep/keep.R"), "if (x) 1").unwrap();
    fs::write(root.join("pkg/R/keep-old.R"), "invalid(").unwrap();
    fs::write(root.join("pkg/R/deep/skip.R"), "invalid(").unwrap();
    fs::write(root.join("pkg/reports/a.qmd"), "```{r}\nif (y) 1\n```").unwrap();
    for (args, count) in [
        (vec!["pkg"], 2),
        (vec!["pkg/R"], 1),
        (vec!["pkg/R/deep/skip.R"], 0),
        (vec!["--stdin-filename", "pkg/R/unsaved.R"], 0),
    ] {
        let out = run(root, &[args.as_slice(), &["--format=json"]].concat(), 0);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["files_scored"], count);
    }
}

#[test]
fn report_options_control_highlights_and_tips_without_changing_findings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("f.R"),
        "ifelse(a, ifelse(b, 1, 0), ifelse(c, 2, 0))",
    )
    .unwrap();
    let check = |settings: &str, mode: &[&str]| {
        fs::write(
            root.join("knalr.toml"),
            format!("max-complexity=1\n[report]\n{settings}"),
        )
        .unwrap();
        let out = run(root, &[mode, &["--format=json", "--fail"]].concat(), 1);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let r = &report["files"][0]["regions"][0];
        assert_eq!(r["score"], 5);
        assert_eq!(r["contribution_count"], 3);
        r.clone()
    };
    let one = check("highlights=1", &[]);
    assert_eq!(one["contributions"].as_array().unwrap().len(), 1);
    assert_eq!(one["suggestion_at"], one["contributions"][0]["at"]);
    for (mode, count) in [(vec![], 1), (vec!["--explain"], 3), (vec!["--summary"], 0)] {
        let r = check("highlights=1\nsuggestions=false", &mode);
        assert_eq!(r["contributions"].as_array().unwrap().len(), count);
        assert!(r.get("suggestion").is_none() && r.get("suggestion_at").is_none());
    }
}

#[test]
fn invalid_policy_is_an_input_error_even_with_an_explicit_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("one.R"), "if (x) 1").unwrap();
    for text in [
        "limit = 2",
        "include = []",
        "include = ['']",
        "include = ['!a']",
        "include = ['[']",
        "exclude = ['[']",
        "exclude = ['!a']",
        "max-complexity = -1",
        "[limits]\ncallbacks = 3",
        "[limits]\nscript = -1",
        "[limits]\nchunk = 1.5",
        "[weights]\nunknown = 3",
        "[weights]\nif = -1",
        "[weights]\ncase-when = 1.5",
        "[weights]\nif = 65536",
        "[weights]\nnesting = -1",
        "[weights]\nhandler = {base = 2}",
        "[weights]\nwhile = {base = 1, nesting = 2, extra = 3}",
        "[weights]\nelse-if = {base = 1, nesting = 3}",
        "[weights]\nvector-or = {base = 1, nesting = 0}",
        "[report]\nhighlights = 0",
        "[report]\nsuggestions = 1",
        "[report]\nsuggestion = true",
        "exclude = [",
    ] {
        fs::write(root.join("knalr.toml"), text).unwrap();
        let out = run(root, &["--format=json", "--max-complexity=1"], 2);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["files_scored"], 0);
        assert!(
            report["errors"][0]["path"]
                .as_str()
                .unwrap()
                .ends_with("knalr.toml")
        );
    }
}

#[test]
fn executable_fences_inside_html_and_caption_text_are_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let fence = "```";
    for gap in ["", "\n"] {
        let doc = format!(
            "<details>\n<summary>Code</summary>\n{gap}{fence}{{r}}\nif (TRUE) 1\n{fence}\n</details>\n\n{fence}{{r}}\n#| fig-cap: |\n#|   eval: false\nif (TRUE) 1\n{fence}\n\n{fence}{{r}}\n#| eval = FALSE\nbroken(\n{fence}\n"
        );
        fs::write(dir.path().join("demo.Rmd"), doc).unwrap();
        let out = run(dir.path(), &["--explain", "--format=json"], 0);
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        let regions = data["files"][0]["regions"].as_array().unwrap();
        assert_eq!(regions.len(), 2);
        assert_eq!(
            data["chunks"],
            serde_json::json!({"selected":2,"skipped":1,"uncertain":0})
        );
        assert_eq!(regions[0]["at"]["line"], 4 + gap.len());
        assert_eq!(regions[1]["score"], 1);
    }
}

#[test]
fn long_pipeline_releases_its_syntax_tree_without_stack_overflow() {
    let dir = tempfile::tempdir().unwrap();
    let code = format!("d{}", " |> filter(x)".repeat(8000));
    fs::write(dir.path().join("chain.R"), code).unwrap();
    let out = run(dir.path(), &["--format=json"], 0);
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["files_scored"], 1);
}

#[test]
fn excessive_pipeline_is_an_incomplete_scan() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("chain.R"),
        "d".to_owned() + &" |> f()".repeat(32769),
    )
    .unwrap();
    let out = run(dir.path(), &["--format=json"], 2);
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        data["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("pipe markers")
    );
}

#[test]
fn excluded_directories_are_pruned_before_reading_ignore_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("R/generated")).unwrap();
    fs::write(root.join("knalr.toml"), "exclude=['R/generated/']").unwrap();
    fs::write(root.join("R/generated/.gitignore"), "bad{a,{{,b,}").unwrap();
    fs::write(root.join("R/generated/bad.R"), "if(").unwrap();
    fs::write(root.join("R/test.R"), "if(a) x").unwrap();
    let out = run(root, &["--format=json"], 0);
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["files_scored"], 1);
    run(root, &["R/generated"], 0);
}

#[test]
fn nesting_groups_include_fixed_branches_and_unscored_case_levels() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("f.R"),
        "function() if(x) {if(a) 1 else if(b) if(c) 2; case_when(y ~ if(z) 3)}",
    )
    .unwrap();
    let out = run(dir.path(), &["--max-complexity=0", "--format=json"], 0);
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    let group = &r["files"][0]["regions"][0]["largest_nesting_group"];
    assert_eq!(group["at"]["column"], 12);
    assert_eq!(group["points"], 3);
}

#[test]
fn stdin_uses_virtual_document_coordinates_and_nearest_policy() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pkg")).unwrap();
    fs::write(
        dir.path().join("pkg/knalr.toml"),
        "include=['*.qmd']\n[limits]\nchunk=2\n[weights]\nif=3",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_knalr"))
        .current_dir(dir.path())
        .args([
            "check",
            "--stdin-filename",
            "pkg/unsaved.qmd",
            "--format=json",
            "--fail",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Intro\n```{r}\nif(x) 1\n```\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["files"][0]["regions"][0]["at"]["line"], 3);
    assert_eq!(report["files"][0]["regions"][0]["score"], 3);
    assert!(!dir.path().join("pkg/unsaved.qmd").exists());
    run(dir.path(), &["--stdin-filename", "bad.txt"], 2);
    run(dir.path(), &["--stdin-filename", "x.R", "--staged"], 2);
}

#[test]
fn summary_shows_children_without_multiplying_parent_scores() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("f.R"),
        "server <- function(){\n observe(if(a) if(b) 1)\n reactive(if(a) 1)\n}",
    )
    .unwrap();
    let out = run(dir.path(), &["--summary"], 0);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("score 0/15  depth 0  lines 4  children 2  highest 3 at 2:2"),
        "{text}"
    );
    let out = run(
        dir.path(),
        &["--summary", "--format=json", "--max-complexity=1", "--fail"],
        1,
    );
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["above_limit"], 1);
    assert_eq!(
        data["files"][0]["regions"][1]["contributions"],
        serde_json::json!([])
    );
}

#[test]
fn json_argument_errors_are_versioned_and_machine_readable() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["--format=json", "--head=HEAD"],
        vec!["--format", "json", "--max-complexity=-1"],
    ] {
        let out = run(dir.path(), &args, 2);
        let r: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(r["cli_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(r["scoring_version"], 3);
        assert_eq!(r["errors"][0]["kind"], "usage");
    }
}

#[test]
fn report_disabled_and_unknown_chunk_options_even_without_findings() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("skip.qmd"), "```{r, eval=FALSE}\n(\n```").unwrap();
    fs::write(
        dir.path().join("maybe.Rmd"),
        "```{r}\n#| eval: !expr params$enabled\n1\n```",
    )
    .unwrap();
    let out = run(dir.path(), &["--format=json"], 0);
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data["files_scored"], 1);
    assert_eq!(
        data["chunks"],
        serde_json::json!({"selected":1,"skipped":1,"uncertain":1})
    );
}
