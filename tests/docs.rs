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
        .filter(|s| s.starts_with("read_sales <-"))
        .collect();
    assert_eq!(sources.len(), 2);
    let before = run("sales.R", &sources[0], false);
    assert!(before.starts_with(&examples(page, "text")[0]), "{before}");
    let after = run("sales.R", &sources[1], true);
    assert!(after.contains("Cognitive complexity 9  ("), "{after}");
}

#[test]
fn scoring_guide_shows_real_excerpts() {
    let sources = examples(GUIDE, "r");
    let reports = examples(GUIDE, "text");
    for (name, code) in [("price.R", 0), ("late.R", 2), ("edit.R", 8)] {
        let expected = reports.iter().find(|r| r.starts_with(name)).unwrap();
        let actual = run(name, &sources[code], true);
        assert!(actual.starts_with(expected), "{name}: {actual}");
    }
}

#[test]
fn scoring_guide_covers_every_r_example_in_document_order() {
    // All scores in each example, including callbacks. A script without
    // contributions has no entry. Each example is an independent file.
    let scores: &[(&str, &[usize])] = &[
        ("nested price checks", &[6]),
        ("early returns", &[2]),
        ("late deliveries", &[6]),
        ("sum", &[0]),
        ("while", &[1]),
        ("repeat", &[3]),
        ("shipping fee", &[3]),
        ("switch", &[1]),
        ("two permissions", &[4]),
        ("shared requirement", &[2]),
        ("filter", &[2]),
        ("data.table filter", &[2]),
        ("three equivalent filters", &[6]),
        ("nested if_else", &[3]),
        ("flat delivery status", &[0]),
        ("nested discounts", &[2]),
        ("flat discounts", &[]),
        ("fifelse", &[3]),
        ("fcase and replace_when", &[]),
        ("if_else inside case_when", &[2]),
        ("pipe", &[1]),
        ("lapply", &[0, 1]),
        ("purrr formula", &[0, 1]),
        ("across", &[0, 2]),
        ("nested Shiny output", &[0, 5]),
        ("simpler Shiny output", &[0, 3]),
        ("reactive and observer", &[0, 1, 1]),
        ("cache error", &[2, 1]),
        ("date fallback", &[1, 0]),
        ("warning log", &[1, 0]),
        ("recursion", &[2]),
        ("test_that", &[0, 1]),
        ("describe and it", &[0, 1]),
        ("model and survey", &[2]),
        ("ggplot2", &[0, 1]),
        ("default argument", &[2]),
        ("S3", &[1]),
        ("S4", &[1]),
        ("S7", &[1]),
        ("R6", &[1]),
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

#[test]
fn survey_example_reports_the_original_document_lines() {
    let guide = GUIDE.replace("\r\n", "\n");
    let source = guide
        .split_once("````markdown\n")
        .unwrap()
        .1
        .split_once("\n````")
        .unwrap()
        .0;
    let reports = examples(&guide, "text");
    let expected = reports
        .iter()
        .find(|r| r.starts_with("survey.qmd:"))
        .unwrap();
    let actual = run("survey.qmd", source, true);
    assert!(actual.starts_with(expected), "{actual}");
}
