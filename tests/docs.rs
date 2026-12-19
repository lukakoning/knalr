//! Run the R examples printed in the user guides through the actual CLI.
//! Only parse the R source. No R installation is needed for these tests.
use std::{fs, process::Command};

fn examples(page: &str, language: &str) -> Vec<String> {
    let opening = format!("```{language}\n");
    page.replace("\r\n", "\n")
        .split(&opening)
        .skip(1)
        .map(|block| block.split_once("\n```").unwrap().0.to_owned())
        .collect()
}

#[test]
fn markdown_examples_accept_windows_and_unix_line_endings() {
    let example = "```r\nprice <- 2\n```\n";
    for ending in ["\n", "\r\n"] {
        assert_eq!(
            examples(&example.replace('\n', ending), "r"),
            ["price <- 2"]
        );
    }
}

fn run(name: &str, source: &str, explain: bool) -> String {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(name), source).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_knalr"));
    command.current_dir(dir.path()).args(["check", name]);
    if explain {
        command.arg("--explain");
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

const GUIDE: &str = include_str!("../docs/scoring.md");

#[test]
fn unit_index_uses_the_json_names_as_limit_keys() {
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../docs/report.schema.json")).unwrap();
    let units = &schema["definitions"]["region"]["properties"]["unit"]["enum"];
    let index = GUIDE
        .split_once("### Unit limits")
        .unwrap()
        .1
        .split_once("### Rule weights")
        .unwrap()
        .0;
    for unit in units.as_array().unwrap() {
        let key = unit.as_str().unwrap();
        assert!(index.contains(&format!("| `{key}` |")), "{key}");
    }
}

#[test]
fn guide_example_shows_a_weight_change_crossing_the_function_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = examples(GUIDE, "r")
        .into_iter()
        .find(|r| r.starts_with("process <-"))
        .unwrap();
    fs::write(root.join("process.R"), source).unwrap();
    let settings = examples(GUIDE, "toml").remove(0);
    let limits = settings.split_once("[weights]").unwrap().0;
    for (config, score, status) in [(limits, 9, 0), (settings.as_str(), 10, 1)] {
        fs::write(root.join("knalr.toml"), config).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_knalr"))
            .current_dir(root)
            .args(["check", "process.R", "--explain", "--fail", "--format=json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(status), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["limits"]["function"], 9);
        let unit = &report["files"][0]["regions"][0];
        assert_eq!(unit["unit"], "function");
        assert_eq!(unit["score"], score);
    }
}

#[test]
fn sales_example_shows_a_finding_and_its_rewrite() {
    let page = include_str!("../README.md");
    let sources: Vec<_> = examples(page, "r")
        .into_iter()
        .filter(|s| s.contains("read_sales <-"))
        .collect();
    assert_eq!(sources.len(), 2);
    let before = run("sales.R", &sources[0], false);
    assert!(before.starts_with(&examples(page, "text")[0]), "{before}");
    let after = run("sales.R", &sources[1], true);
    assert!(after.contains("Cognitive complexity 9  ("), "{after}");
}

// Each source block is immediately followed by its full --explain report.
// Only the final file summary is left out of the guide.
fn check_reports(open: &str, close: &str) {
    let guide = GUIDE.replace("\r\n", "\n");
    assert!(guide.contains(open));
    for example in guide.split(open).skip(1) {
        let (source, rest) = example.split_once(close).unwrap();
        let report = rest
            .trim_start()
            .strip_prefix("```text\n")
            .unwrap_or_else(|| panic!("missing --explain output for {source}"))
            .split_once("\n```")
            .unwrap()
            .0;
        let (name, _) = report.split_once(':').unwrap();
        assert!(!name.contains(['/', '\\']));
        let actual = run(name, source, true);
        let (details, _) = actual.rsplit_once("Files scored: ").unwrap();
        assert_eq!(report, details.trim_end(), "{name}: {source}");
    }
}

#[test]
fn scoring_guide_shows_explain_output_for_every_r_example() {
    check_reports("```r\n", "\n```");
}

#[test]
fn survey_example_reports_the_original_document_lines() {
    check_reports("````markdown\n", "\n````");
    assert!(GUIDE.contains("survey.qmd:4:1  <chunk estimate>"));
    assert!(GUIDE.contains("survey.qmd:9:1  <chunk display>"));
}

#[test]
fn scoring_guide_covers_every_r_example_in_document_order() {
    // All scores in each example, including callbacks. Each example is an
    // independent file.
    let scores: &[(&str, &[usize])] = &[
        ("fixed and nested decisions in a loop", &[9]),
        ("nested checks", &[3]),
        ("early returns", &[2]),
        ("else if", &[3]),
        ("switch", &[1]),
        ("loop body", &[3]),
        ("direct recursion", &[2]),
        ("runs of short-circuit operators", &[2]),
        ("mixed vector conditions", &[3]),
        ("named vector conditions", &[0]),
        ("implicit and explicit AND", &[4]),
        ("nested vector choice", &[3]),
        ("nested result in case_when", &[2]),
        ("flat case_when", &[0]),
        ("named handler and its body", &[1, 1]),
        ("model formula and subset", &[2]),
        ("quoted and evaluated choices", &[2]),
        ("injection", &[2]),
        ("script and function", &[1, 2]),
        ("default in a nested function", &[0, 2]),
        ("explicit and formula callbacks", &[0, 2, 0, 2]),
        ("Shiny renderers", &[0, 2, 1]),
        ("individual tests", &[1, 0]),
        ("linear pipeline", &[0]),
        ("order total after a join", &[0]),
        ("successive and nested joins", &[0, 0]),
        ("binding three inputs", &[0]),
    ];
    let sources = examples(GUIDE, "r");
    assert_eq!(sources.len(), scores.len());
    for (source, &(label, expected)) in sources.iter().zip(scores) {
        let regions = knalr::analyze(source).unwrap();
        let actual: Vec<_> = regions.iter().map(|r| r.score).collect();
        assert_eq!(actual, expected, "{label}: {source}");
    }
}
