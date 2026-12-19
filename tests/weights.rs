use serde_json::Value;
use std::{collections::BTreeMap, fs, process::Command};

const EXAMPLE: &str = include_str!("../examples/knalr.example.toml");

fn check(source: &str, settings: &str, args: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.R"), source).unwrap();
    fs::write(dir.path().join("knalr.toml"), settings).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_knalr"))
        .current_dir(dir.path())
        .arg("check")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn report(source: &str, settings: &str) -> Value {
    serde_json::from_str(&check(source, settings, &["--explain", "--format=json"])).unwrap()
}

#[test]
fn example_lists_every_charge_and_each_override_reaches_its_own_r_construct() {
    let source = r#"
    f <- function(x) {
        if (x) 1 else if (y) 2 else 3
        for (i in xs) next
        while (x) break
        repeat break
        switch(x, a, b)
        ifelse(x, case_when(y ~ 1), 2)
        dplyr::if_else(x, replace_when(y, z ~ 1), 2)
        data.table::fifelse(x, data.table::fcase(y, 1), 2)
        tryCatch(g(), error = identity)
        rlang::try_fetch(g(), error = identity)
        withCallingHandlers(g(), warning = identity)
        x && y || z
        x & y | z
        filter(df, x, y | z)
        filter(df, x & if_any(c(y, z)))
        f(x)
        f(y)
    }"#;
    let keys = [
        ("if", "if"),
        ("else-if", "else if"),
        ("else", "else"),
        ("for", "for"),
        ("while", "while"),
        ("repeat", "repeat"),
        ("switch", "switch"),
        ("ifelse", "ifelse"),
        ("if-else", "if_else"),
        ("fifelse", "fifelse"),
        ("case-when", "case_when"),
        ("replace-when", "replace_when"),
        ("fcase", "fcase"),
        ("handler", "handler"),
        ("calling-handler", "calling handler"),
        ("short-circuit-and", "&&"),
        ("short-circuit-or", "||"),
        ("vector-and", "&"),
        ("vector-or", "|"),
        ("implicit-and", "implicit &"),
        ("implicit-or", "implicit |"),
        ("recursion", "recursion"),
    ];
    let baseline = report(source, "");
    let example = report(source, EXAMPLE);
    assert_eq!(example["files"], baseline["files"]);
    assert!(baseline.get("weights").is_none());
    assert_eq!(
        example["weights"].as_object().unwrap().len(),
        keys.len() + 1
    );
    assert_eq!(example["weights"]["nesting"], 1);
    // The guide pairs each TOML key with the label emitted by the scorer.
    // Pipes in Markdown table cells are escaped, including in inline code.
    let guide = include_str!("../docs/scoring.md").replace("\\|", "|");
    let mut settings = String::from("[weights]\nnesting=0\n");
    let mut expected = BTreeMap::new();
    for (i, (key, kind)) in keys.iter().enumerate() {
        assert_eq!(example["weights"][key], 1, "{key}");
        assert!(guide.contains(&format!("| `{key}` | `{kind}` |")), "{key}");
        settings.push_str(&format!("{key} = {}\n", i + 2));
        expected.insert(*kind, i + 2);
    }
    let weighted = report(source, &settings);
    let r = &weighted["files"][0]["regions"][0];
    let points = r["contributions"].as_array().unwrap();
    let actual = points
        .iter()
        .map(|p| {
            (
                p["kind"].as_str().unwrap(),
                p["points"].as_u64().unwrap() as usize,
            )
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(actual, expected);
    assert_eq!(
        points.iter().filter(|p| p["kind"] == "recursion").count(),
        1
    );
    assert_eq!(
        r["score"],
        points
            .iter()
            .map(|p| expected[p["kind"].as_str().unwrap()])
            .sum::<usize>()
    );
    assert!(r.get("largest_nesting_group").is_none());
}

#[test]
fn weighted_breakdowns_survive_shortening_and_fixed_branches() {
    let source = "f <- function(x) if (x) { for (i in xs) if (y) 1; ifelse(a,1,2) } else 3";
    let settings = "max-complexity=1\n[weights]\nnesting=2\nif=2\nfor={base=0,nesting=3}\nelse=4";
    let full = check(source, settings, &["--explain"]);
    let short = check(source, settings, &[]);
    for text in [&full, &short] {
        assert!(
            text.contains("9 base points + 9 nesting points = 18"),
            "{text}"
        );
        assert!(
            text.contains("adds 7 nesting points across 3 decisions"),
            "{text}"
        );
    }
    assert!(full.contains("(0 + 3 for nesting)"));
    assert!(full.contains("(2 + 4 for nesting)"));
    assert!(short.contains("2 more contributions add 5 points"));
}

#[test]
fn zero_costs_preserve_structure_and_weighted_child_summaries() {
    let source =
        "if(a) if(b) x; f <- function() { if (x) for(i in xs) next; map(xs, ~ ifelse(.x,1,2)) }";
    let result = report(source, "[weights]\nif=0\nfor={base=1,nesting=3}\nifelse=6");
    let rows = &result["files"][0]["regions"];
    assert_eq!(rows[0]["score"], 0);
    assert_eq!(rows[0]["max_depth"], 2);
    assert_eq!(rows[0]["contribution_count"], 0);
    assert_eq!(rows[1]["score"], 4);
    assert_eq!(rows[1]["children"]["highest_score"], 6);
    assert_eq!(rows[2]["score"], 6);
    assert_eq!(rows[2]["contributions"][0]["depth"], 0);
}
