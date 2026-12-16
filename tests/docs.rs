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
}

#[test]
fn scoring_guide_covers_every_r_example_in_document_order() {
    // All scores in each example, including callbacks. Each example is an
    // independent file.
    let scores: &[(&str, &[usize])] = &[
        ("nested order checks", &[16]),
        ("early returns", &[7]),
        ("late deliveries", &[6]),
        ("sum", &[0]),
        ("while", &[1]),
        ("repeat", &[3]),
        ("file extension checks", &[4]),
        ("switch", &[1]),
        ("two permissions", &[4]),
        ("shared requirement", &[2]),
        ("mixed eligibility rules", &[3]),
        ("named eligibility rules", &[0]),
        ("filter", &[2]),
        ("data.table filter", &[2]),
        ("filter and filter_out", &[4]),
        ("nested delivery status", &[17]),
        ("flat delivery status", &[1]),
        ("nested discounts", &[2]),
        ("flat discounts", &[0]),
        ("fifelse", &[3]),
        ("fcase and replace_when", &[0]),
        ("if_else inside case_when", &[2]),
        ("linear transformations", &[0]),
        ("successive joins", &[0]),
        ("nested joins", &[0]),
        ("binding three tables", &[0]),
        ("lapply site model", &[0, 2]),
        ("purrr site model", &[0, 2]),
        ("across", &[0, 2]),
        ("nested Shiny output", &[0, 2, 12]),
        ("simpler Shiny output", &[0, 2, 6]),
        ("reactive and observer", &[0, 1, 1]),
        ("cache error", &[2, 1]),
        ("date fallback", &[1, 0]),
        ("warning log", &[1, 0]),
        ("recursion", &[2]),
        ("conditional import test", &[6]),
        ("separate import tests", &[0, 0]),
        ("describe and it", &[0, 1]),
        ("model and survey", &[2]),
        ("ggplot2", &[0, 1]),
        ("default argument in nested function", &[0, 2]),
        ("nested S3 invoice display", &[8]),
        ("S3 invoice display with early returns", &[4]),
        ("S4 survey summary", &[3]),
        ("S7 date validator and formatter", &[5, 1]),
        ("R6 cart methods", &[2, 2]),
        ("quote and eval", &[2]),
        ("expr and eval_tidy", &[2]),
        ("injection", &[2]),
    ];
    let sources = examples(GUIDE, "r");
    assert_eq!(sources.len(), scores.len());
    for (source, &(label, expected)) in sources.iter().zip(scores) {
        let regions = knalr::analyze(source).unwrap();
        let actual: Vec<_> = regions.iter().map(|r| r.score).collect();
        assert_eq!(actual, expected, "{label}: {source}");
    }
}
