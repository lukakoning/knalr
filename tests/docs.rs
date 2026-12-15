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

#[test]
fn guides_quote_real_output_and_show_the_effect_of_each_rewrite() {
    for (page, files) in [
        (include_str!("../README.md"), &[("sales.R", 9, false)][..]),
        (
            include_str!("../docs/checks.md"),
            &[
                ("late.R", 0, true),
                ("edit.R", 2, true),
                ("price.R", 2, true),
                ("server.R", 3, true),
            ][..],
        ),
    ] {
        let sources: Vec<_> = examples(page, "r")
            .into_iter()
            .filter(|s| s.contains("<- function(") || s.contains("<- renderText("))
            .collect();
        let reports = examples(page, "text");
        assert_eq!(
            sources.len(),
            2 * files.len(),
            "expected before and after examples"
        );
        assert!(reports.len() >= files.len(), "missing sample CLI output");
        for (i, &(name, score, explain)) in files.iter().enumerate() {
            let before = run(name, &sources[2 * i], explain);
            assert!(before.starts_with(&reports[i]), "{name}: {before}");
            let after = run(name, &sources[2 * i + 1], true);
            assert!(
                after.contains(&format!("Cognitive complexity {score}  (")),
                "{name}: {after}"
            );
        }
    }
}

#[test]
fn survey_example_reports_the_original_document_lines() {
    let guide = include_str!("../docs/checks.md").replace("\r\n", "\n");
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
