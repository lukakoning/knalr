use knalr::{Position, analyze};

fn scores(source: &str) -> Vec<usize> {
    analyze(source).unwrap().iter().map(|r| r.score).collect()
}

#[test]
fn shared_research_examples() {
    let regions = analyze(include_str!("../docs/research/cases.R")).unwrap();
    let actual: Vec<_> = regions.iter().map(|r| (r.name.as_str(), r.score)).collect();
    assert_eq!(
        actual,
        [
            ("nested", 6),
            ("guards", 3),
            ("chain", 1),
            ("alternate", 2),
            ("extract", 1),
            ("helper", 3),
            ("silence", 0),
            ("error", 0),
            ("copied", 3)
        ]
    );
}

#[test]
fn closures_reset_depth_in_defaults_and_loop_bodies() {
    let regions = analyze(
        r"outer <- function(f = \(x) if (x) 1) {
        while (ok) lapply(xs, function(x) if (x) stop())
    }",
    )
    .unwrap();
    assert_eq!(regions.len(), 3);
    assert_eq!(regions[0].name, "outer");
    assert_eq!(regions[1].name, "f");
    assert_eq!(regions[2].name, "<anonymous>");
    for r in &regions[1..] {
        assert_eq!(r.enclosing, Some(regions[0].at));
    }
    assert!(regions.iter().all(|r| r.score == 1));
}

#[test]
fn consecutive_logical_runs_follow_source_order() {
    for (expr, score) in [
        ("a && b && (c && d)", 1),
        ("a && b || c && d", 3),
        ("a || (b && c) || d", 3),
        ("a && test(b && c) && d", 2),
        ("x & y | z", 0),
        ("ifelse(x, y, z) |> print()", 0),
    ] {
        assert_eq!(scores(&format!("f = function() {expr}")), [score], "{expr}");
    }
}

#[test]
fn direct_ladder_and_braced_nested_decision_differ() {
    assert_eq!(scores("while (x) if (a) b else if (c) d else e"), [5]);
    assert_eq!(scores("while (x) if (a) b else { if (c) d else e }"), [8]);
    assert_eq!(scores("if(a) { { if(b) x } }"), [3]);
    assert_eq!(scores("if(a) if(b) x"), [3]);
}

#[test]
fn loops_switch_and_script_have_separate_attribution() {
    let source = "for (i in xs) repeat { if (i) break }
        f <- function(x) switch(if (x) 1, a = , b = if (x) 1, 0)";
    let regions = analyze(source).unwrap();
    assert_eq!(regions[0].name, "<script>");
    assert_eq!(regions[0].score, 6);
    let points: Vec<_> = regions[1]
        .contributions
        .iter()
        .map(|p| (p.kind, p.points))
        .collect();
    assert_eq!(points, [("switch", 1), ("if", 1), ("if", 2)]);
}

#[test]
fn locations_are_one_based_in_unicode_source() {
    let regions = analyze("\u{feff}# hello\r\nf <- function(a) { '🙂'; if (a && b) a }").unwrap();
    assert_eq!(regions[0].at, Position { line: 2, column: 6 });
    assert_eq!(
        regions[0].contributions[0].at,
        Position {
            line: 2,
            column: 25
        }
    );
    assert_eq!(
        regions[0].contributions[1].at,
        Position {
            line: 2,
            column: 31
        }
    );
}

#[test]
fn invalid_source_is_never_scored() {
    assert!(analyze("# no decisions\n").unwrap().is_empty());
    let error = analyze("f <- function(x) {\n if () 1\n}").unwrap_err();
    assert_eq!(error.at.unwrap().line, 2);
    assert!(!error.message.is_empty());
}
