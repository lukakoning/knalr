use knalr::compare::{Change, Kind, Snapshot, compare};
use std::path::Path;

fn snapshot(path: &str, source: &str) -> Snapshot {
    let mut snapshot = Snapshot::default();
    snapshot.add(Path::new(path), source).unwrap();
    snapshot
}

fn diff(old: &str, new: &str, limit: usize) -> Vec<Change> {
    compare(snapshot("a.R", old), snapshot("a.R", new), limit)
}

#[test]
fn enforce_only_increases_strictly_over_limit() {
    let low = "f <- function(x) if (x) 1";
    let high = "f <- function(x) if (x) if (y) 1";
    let change = diff(low, high, 1).pop().unwrap();
    assert!(change.regression);
    let point = change.largest_new_contribution.unwrap();
    assert_eq!((point.kind, point.points, point.at.column), ("if", 2, 25));
    assert!(!diff(low, high, 3)[0].regression);
    assert!(!diff(high, low, 0)[0].regression);
    assert!(!diff(high, &format!("# comment\n{high}"), 1)[0].regression);
    assert!(diff("", high, 1)[0].regression);
    assert_eq!(diff(high, "", 1)[0].kind, Kind::Removed);
}

#[test]
fn moves_require_identical_tokens_and_copies_remain_new() {
    let old = "f <- function() if (x) 'a b'";
    let other = "g <- function() { if (x) 'ab' }";
    let renamed = "g <- function() if(x) # note\n'a b'";
    let moved = compare(snapshot("a.R", old), snapshot("b.R", renamed), 0);
    assert_eq!(moved[0].kind, Kind::Moved);
    assert!(!moved[0].regression);
    let changes = diff(old, &format!("{old}\n{renamed}"), 0);
    assert_eq!(changes[0].kind, Kind::Unchanged);
    assert!(changes[1].regression);
    assert!(diff(old, other, 0).iter().any(|c| c.regression));
}

#[test]
fn enclosing_bindings_and_callback_roles_disambiguate() {
    let before = "a <- function() lapply(xs, function(x) if(x) 1)\nb <- function() lapply(xs, function(x) 0)";
    let after = "b <- function() lapply(xs, function(x) if(x) 1)\na <- function() lapply(xs, function(x) 0)";
    let changes = diff(before, after, 0);
    assert_eq!(changes[1].kind, Kind::Increased);
    assert!(changes[1].regression);
    assert_eq!(changes[3].kind, Kind::Decreased);
}

#[test]
fn duplicate_names_are_reviewed_without_guessing_by_line() {
    let old = "f <- function() 1\nf <- function() 2";
    let new = "f <- function() if(a) 3\nf <- function() if(b) 4";
    let changes = diff(old, new, 0);
    assert_eq!(changes.len(), 4);
    assert!(
        changes
            .iter()
            .all(|c| c.kind == Kind::Ambiguous && !c.regression)
    );
}

#[test]
fn same_call_with_one_unchanged_sibling_leaves_one_unambiguous_match() {
    let old = "lapply(xs, function(x) if (x) 1)\nlapply(xs, function(x) 2)";
    let new = "lapply(xs, function(x) 2)\nlapply(xs, function(x) if(x) if(y) if(z) 1)";
    let changes = diff(old, new, 4);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].kind, Kind::Unchanged);
    assert!(changes[1].regression);
    assert_eq!(changes[1].before.as_ref().unwrap().region.score, 1);
}

#[test]
fn identical_callback_bodies_can_be_disambiguated_by_their_callers() {
    let old = "lapply(first, function(x) 1)\nlapply(second, function(x) 1)";
    let new = "lapply(second, function(x) if(x) 1)\nlapply(first, function(x) if(x) if(y) 1)";
    let changes = diff(old, new, 1);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].before.as_ref().unwrap().region.at.line, 2);
    assert_eq!(changes[1].before.as_ref().unwrap().region.at.line, 1);
    assert!(changes[1].regression);
}

#[test]
fn newly_wrapped_checks_keep_their_previous_cost() {
    let old = "f <- function(x) {\n  if (a) {\n    if (b) keep(x)\n  }\n}";
    let new = old.replace(
        "    if (b) keep(x)",
        "    if (ready) {\n      if (b) keep(x)\n    }",
    );
    let change = diff(old, &new, 3).pop().unwrap();
    let highlight = change.largest_new_contribution.unwrap();
    assert_eq!(highlight.at.line, 3);
    assert_eq!(highlight.points, 2);
    let after = change.after.unwrap();
    let inner = &after.region.contributions[2];
    assert_eq!((inner.points, inner.previous_points), (3, Some(2)));
    let reverse = diff(&new, old, 3).pop().unwrap();
    assert!(reverse.largest_new_contribution.is_none());
}

#[test]
fn identical_lines_do_not_claim_an_individual_previous_cost() {
    let old = "f <- function() {\n if(x) y\n if(x) y\n}";
    let new = "f <- function() {\n if(x) y\n if(a) {\n if(x) y\n }\n}";
    let after = diff(old, new, 1).pop().unwrap().after.unwrap();
    assert!(
        after
            .region
            .contributions
            .iter()
            .all(|p| p.previous_points.is_none())
    );
}

#[test]
fn inserted_guard_is_highlighted_even_if_an_old_one_has_the_same_cost() {
    let old = "f <- function(x) {\n  if (is.na(x)) return(0)\n  x\n}";
    let new = old.replace("  if", "  if (is.null(x)) return(0)\n  if");
    let change = diff(old, &new, 1).pop().unwrap();
    let point = change.largest_new_contribution.as_ref().unwrap();
    assert_eq!(point.at.line, 2);
    assert_eq!(point.excerpt, "if (is.null(x)) return(0)");
    assert!(!serde_json::to_string(&change).unwrap().contains("is.null"));
}

#[test]
fn adding_data_branches_cannot_fail_a_comparison() {
    let before = "f <- function() if (ready) left_join(x, y)";
    let after = "f <- function() if (ready) x |> left_join(y |> filter(active))";
    let change = diff(before, after, 0).pop().unwrap();
    assert!(!change.regression);
    assert!(change.largest_new_contribution.is_none());
    assert_eq!(change.before.unwrap().region.transformation_branches, 0);
    let new = change.after.unwrap().region;
    assert_eq!(
        (new.score, new.max_depth, new.transformation_depth),
        (1, 1, 1)
    );
}

#[test]
fn pipe_rewrite_does_not_change_the_gate() {
    let direct = "f <- function() if (active && ready) if (valid) ifelse(x, ifelse(y, ifelse(z, 1, 0), 0), 0)";
    let pipe = direct.replace("ifelse(x, ", "x |> ifelse(");
    let change = diff(&pipe, direct, 15).pop().unwrap();
    assert_eq!(change.before.unwrap().region.score, 16);
    assert_eq!(change.after.unwrap().region.score, 16);
    assert!(!change.regression);
}

#[test]
fn dispatch_signatures_match_even_if_all_methods_change_and_move() {
    for (a, b, suffix) in [
        ("draw.red <- ", "draw.blue <- ", ""),
        (
            "method(draw, list(red, big)) <- ",
            "method(draw, list(blue, big)) <- ",
            "",
        ),
        (
            "setMethod('draw', signature(x='red'), ",
            "setMethod('draw', signature(x='blue'), ",
            ")",
        ),
        (
            "setMethod(f='draw', signature=c('red'), definition=",
            "setMethod(f='draw', signature=c('blue'), definition=",
            ")",
        ),
    ] {
        let old = format!("{a}function(x) 1{suffix}\n{b}function(x) 1{suffix}");
        let new = format!("{b}function(x) if(x) 1{suffix}\n{a}function(x) if(x) if(y) 1{suffix}");
        let changes = diff(&old, &new, 1);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].before.as_ref().unwrap().region.at.line, 1);
        assert!(changes[1].regression);
        assert!(!changes[0].regression);
    }
}

#[test]
fn parentheses_preserve_the_role_of_an_edited_formula() {
    let changes = diff("map(xs, ~ if(a) .x)", "map(xs, ((~ if(a) if(b) .x)))", 1);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, Kind::Increased);
}

#[test]
fn detect_index_formula_rewrite_cannot_trip_the_caller_limit() {
    let source = |predicate: &str| {
        format!(
            "f <- function(xs) if(length(xs)) purrr::detect_index(xs, {predicate} if(a) if(b) if(c) if(d) .x else FALSE else FALSE else FALSE else FALSE)"
        )
    };
    let changes = knalr::compare::compare_with_limits(
        snapshot("a.R", &source("function(.x)")),
        snapshot("a.R", &source("~")),
        |unit| {
            if unit == knalr::UnitKind::Callback {
                14
            } else {
                15
            }
        },
    );
    assert_eq!(changes.len(), 2);
    for (change, score) in changes.iter().zip([1, 14]) {
        assert!(!change.regression);
        assert_eq!(change.before.as_ref().unwrap().region.score, score);
        assert_eq!(change.after.as_ref().unwrap().region.score, score);
    }
}

#[test]
fn map_formula_uses_the_same_git_role_as_an_anonymous_function() {
    let old = "f <- function() if (a) purrr::map(xs, function(x) if(x) 1)";
    let new = "f <- function() if (a) purrr::map(xs, ~ if(.x) if(y) 1)";
    let changes = diff(old, new, 2);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].kind, Kind::Increased);
    assert!(changes[1].regression);
}

#[test]
fn reordered_shiny_observers_are_matched_by_input() {
    let old = "server <- function() {
      observeEvent(input$a, 1)
      observeEvent(input$b, 1)
    }";
    let new = "server <- function() {
      observeEvent(input$b, if (b) 1)
      observeEvent(input$a, if (x) if(y) 1)
    }";
    let changes = diff(old, new, 1);
    assert_eq!(changes.len(), 3);
    assert_eq!(changes[2].before.as_ref().unwrap().region.at.line, 2);
    assert!(changes[2].regression);
    assert!(!changes[1].regression);
}

#[test]
fn tests_match_by_description_instead_of_position_or_combined_score() {
    let old = "test_that('a', if (x) 1)\ntest_that('b', 0)";
    let new = "test_that('b', if (b) 1)\ntest_that('a', if (x) if (y) 1)";
    let changes = diff(old, new, 1);
    assert_eq!(changes.len(), 2);
    assert!(!changes[0].regression);
    assert!(changes[1].regression);
    assert_eq!(changes[1].before.as_ref().unwrap().region.score, 1);
    let extra = format!("{old}\ntest_that('c', if (y) 2)");
    assert!(!diff(old, &extra, 1).iter().any(|c| c.regression));
}

#[test]
fn git_tracks_named_outputs_and_column_callbacks_through_edits() {
    let old = "output$one <- renderDT(1)\noutput$two <- renderDT(2)";
    let new = "output$two <- renderDT(if(x) 1)\noutput$one <- renderDT(if(x) if(y) 2)";
    let changes = diff(old, new, 1);
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].before.as_ref().unwrap().region.at.line, 1);
    assert!(changes[1].regression);
    let old = r"across(cols, .fns = \(x) if(a) x)";
    let new = "across(cols, .fns = ~ if(a) if(b) .x)";
    let changes = diff(old, new, 1);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, Kind::Increased);
    assert!(changes[0].regression);
}

#[test]
fn piped_callbacks_follow_their_effective_inputs_across_rewrites() {
    let low = "function(x) if(x) 1";
    let high = "function(x) if(x) if(y) 1";
    for pipe in ["|>", "%>%"] {
        for first in [low, high] {
            let old = format!("xs {pipe} lapply({low})\nys {pipe} lapply({first})");
            for new in [
                format!("ys {pipe} lapply({low})\nxs {pipe} lapply({high})"),
                format!("lapply(ys,{low})\nlapply(xs,{high})"),
            ] {
                let changes = diff(&old, &new, 2);
                assert_eq!(changes.len(), 2);
                assert_eq!(changes[1].before.as_ref().unwrap().region.at.line, 1);
                assert!(changes[1].regression);
            }
        }
    }
}

#[test]
fn deferred_fingerprints_track_the_body_including_piped_expressions() {
    let old = "test_that('old', { if(x) if(y) 1 })";
    let moved = diff(old, &old.replace("old", "new"), 1);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].kind, Kind::Moved);
    assert!(!moved[0].regression);
    let copied = diff(old, &format!("{old}\n{}", old.replace("old", "copy")), 1);
    assert!(copied[1].regression);
    let old = "r <- {\n if(x) if(y) 1\n} |>\n reactive()";
    let edited = diff(old, &old.replace("if(y)", "if(z)"), 1);
    assert_eq!(edited[0].kind, Kind::Modified);
    let r = &edited[0].after.as_ref().unwrap().region;
    assert_eq!((r.span_start.unwrap().line, r.at.line, r.lines), (1, 4, 4));
}

#[test]
fn replacing_a_trigger_and_its_handler_requires_review() {
    let changes = diff(
        "observeEvent(input$old,if(x) if(y) if(z) 1)",
        "observeEvent(input$new,if(a) if(b) 2)",
        2,
    );
    assert_eq!(changes.len(), 2);
    assert!(
        changes
            .iter()
            .all(|c| c.kind == Kind::Ambiguous && !c.regression)
    );
}

#[test]
fn moving_a_passing_function_to_a_stricter_callback_limit_is_a_new_breach() {
    let f = "function(x) if(x) if(y) 1";
    let c = knalr::compare::compare_with_limits(
        snapshot("a.R", &format!("f <- {f}")),
        snapshot("a.R", &format!("lapply(xs,{f})")),
        |unit| {
            if unit == knalr::UnitKind::Callback {
                1
            } else {
                10
            }
        },
    );
    assert_eq!(c[0].kind, Kind::Moved);
    assert!(c[0].regression && c[0].newly_over_unit_limit);
    assert!(c[0].largest_new_contribution.is_none());
}

#[test]
fn direct_and_piped_shiny_decorators_keep_named_output_identity() {
    for wrapper in ["bindCache", "bindEvent"] {
        let direct = format!("output$a <- {wrapper}(renderText(if(ok) 1), input$x)");
        let piped = format!("output$a <- renderText(if(yes) 1) |> {wrapper}(input$x)");
        for (old, new) in [(&direct, &piped), (&piped, &direct)] {
            let changes = diff(old, new, 0);
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].kind, Kind::Modified);
            assert!(!changes[0].regression);
        }
    }
}

#[test]
fn replacing_a_trigger_alone_is_a_modification() {
    let changes = diff(
        "observeEvent(input$old, if(x) 1)",
        "observeEvent(input$new, if(x) 1)",
        0,
    );
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, Kind::Modified);
    assert!(!changes[0].regression);
}
