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
            ("silence", 1),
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
        ("x & y | z", 2),
        ("ifelse(x, y, z) |> print()", 1),
    ] {
        assert_eq!(scores(&format!("f = function() {expr}")), [score], "{expr}");
    }
}

#[test]
fn only_a_lone_if_continues_the_ladder_inside_braces() {
    for arm in [
        "if (c) d else e",
        "{ if (c) d else e }",
        "({ # continue\n { if (c) d else e } })",
    ] {
        let r = analyze(&format!("while (x) if (a) b else {arm}")).unwrap();
        assert_eq!((r[0].score, r[0].max_depth), (5, 2));
        assert_eq!(r[0].contributions[2].kind, "else if");
    }
    for arm in [
        "{ setup(); if (c) d else e }",
        "{ if (c) d else e; done() }",
    ] {
        assert_eq!(scores(&format!("while (x) if (a) b else {arm}")), [8]);
    }
    let r = analyze("if(a) x else { if(b) y else { if(c) if(d) z } }").unwrap();
    assert_eq!(r[0].score, 5);
    assert_eq!(r[0].contributions[3].parent, Some("else if"));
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

#[test]
fn vectorised_branches_count_but_flat_tables_stay_cheap() {
    assert_eq!(
        scores(
            "f <- function(x) ifelse(x,1,ifelse(x,2,ifelse(x,3,ifelse(x,4,ifelse(x,5,ifelse(x,6,7))))))"
        ),
        [21]
    );
    assert_eq!(scores("base::ifelse(x, dplyr::if_else(y, a, b), z)"), [3]);
    assert_eq!(
        scores("if_else(false=if(x) 1, condition=if(y) TRUE, true=2)"),
        [4]
    );
    assert_eq!(scores("f <- function(x) pkg::ifelse(x,1,2)"), [0]);
    assert_eq!(
        scores("f <- function(x) dplyr::case_when(x>1 ~ 2, x<0 ~ 0)"),
        [0]
    );
    assert_eq!(scores("base::switch(which, first=1, second=if(x) y)"), [3]);
}

#[test]
fn conditional_selectors_respect_r_matching_and_switch_position() {
    for expr in [
        "switch('EXPR', EXPR=if(a) 1 else 2)",
        "switch('test', test=if(a) 1 else 2)",
        "'EXPR' |> switch(EXPR=if(a) 1 else 2)",
    ] {
        assert_eq!(scores(expr), [4], "{expr}");
    }
    for expr in [
        "ifelse(te=if(a) TRUE else FALSE, yes=1, no=2)",
        "dplyr::if_else(1, con=if(a) TRUE else FALSE, 2)",
        "data.table::fifelse(1, 2, t=if(a) TRUE else FALSE)",
        "ifelse(if(a) 1, te=TRUE, 2)",
    ] {
        assert_eq!(scores(expr), [3], "{expr}");
    }
    assert_eq!(scores("ifelse(if(a) TRUE, y=if(b) 1, n=2)"), [4]);
}

#[test]
fn bquote_visits_injections_once_in_the_construction_context() {
    for (expr, expected) in [
        ("bquote(if(x) if(y) 1 else 2)", 0),
        ("base::bquote(function() .(if(x) 1 else 2))", 2),
        ("bquote(if(x) .(if(y) 1 else 2))", 2),
        ("eval(bquote(if(x) .(if(y) 1 else 2)))", 3),
        ("eval(bquote(quote(.(if(x) 1))))", 1),
        ("bquote(f(..(if(x) xs)))", 0),
        ("bquote(f(..(if(x) xs)), env, TRUE)", 1),
        ("bquote(sp=TRUE, ex=f(..(if(x) xs)), wh=if(y) env)", 2),
        ("bquote(f(..(if(x) xs)), splice=if(y) TRUE)", 1),
        ("bquote(if(x) .(quote(if(y) 1)))", 0),
        ("bquote(other::.(if(x) a))", 0),
        ("other::bquote(if(x) y)", 1),
    ] {
        assert_eq!(
            scores(&format!("f <- function() {expr}")),
            [expected],
            "{expr}"
        );
    }
    assert_eq!(scores("function(bquote) bquote(if(x) 1)"), [1]);
    assert_eq!(
        scores("function() eval(bquote(function() if(x) .(if(y) a else b)))"),
        [2, 1]
    );
}

#[test]
fn quoted_syntax_is_data_but_substitute_evaluates_its_environment() {
    for call in [
        "quote(if(a) if(b) c)",
        "base::quote(function() if(x) y)",
        "expression(if(x) 1, if(y) 2)",
        "alist(x = if(z) TRUE)",
        "substitute(if(x) 1, list())",
    ] {
        assert_eq!(scores(&format!("f <- function() {call}")), [0], "{call}");
    }
    assert_eq!(
        scores("substitute(env=if (x) a else b, expr=if (y) z)"),
        [2]
    );
    assert_eq!(scores("other::quote(if(x) 1)"), [1]);
    assert_eq!(scores("f <- function(quote) quote(if(x) 1)"), [1]);
    assert_eq!(scores("f <- function(ifelse) ifelse(x, y, z)"), [0]);
}

#[test]
fn package_level_definitions_do_not_hide_their_api_in_other_functions() {
    let r = analyze("observe <- function(x) x\nf <- function() observe(if (x) y)").unwrap();
    assert_eq!(r.len(), 3);
    assert_eq!((r[1].score, r[2].score), (0, 1));
    assert_eq!(r[2].name, "<observe>");
    assert_eq!(
        scores("function() { observe <- function(x) x; function() observe(if (x) y) }"),
        [0, 0, 1]
    );
}

#[test]
fn direct_bindings_shadow_special_calls_in_source_order() {
    assert_eq!(scores("f <- function() { f <- 1; f() }"), [1]);
    assert_eq!(
        scores("f <- function(x) { quote <- function(v) v; quote(if(x) 1 else 2) }"),
        [2, 0]
    );
    assert_eq!(scores("f <- function(n) { f <- identity; f(n) }"), [0]);
    assert_eq!(
        scores("f <- function(n) { f(n); f <- identity; f(n) }"),
        [1]
    );
    assert_eq!(
        scores("f <- function(quote) function(x) quote(if (x) 1)"),
        [0, 1]
    );
    assert_eq!(
        scores("f <- function(quote) { quote <- function(x) quote(x); quote(1) }"),
        [0, 1]
    );
    assert_eq!(
        scores("quote <- identity; quote(if (a) 1); base::quote(if (b) 2)"),
        [1]
    );
    assert_eq!(
        scores("function() { ifelse(x,1,2); ifelse <- function(...) 0; ifelse(x,1,2) }"),
        [1, 0]
    );
    assert_eq!(scores("function() { ifelse <- 1; ifelse(x,1,2) }"), [1]);
    assert_eq!(
        scores("function() { if (x) { quote <- identity }; quote(if (b) 2) }"),
        [1]
    );
    assert_eq!(scores("f <- (function(x) f(x))"), [1]);
}

#[test]
fn recursion_is_one_charge_in_the_directly_assigned_function() {
    assert_eq!(
        scores("fib <- function(n) { if (n<2) return(n); fib(n-1) + fib(n-2) }"),
        [2]
    );
    assert_eq!(scores("f <- function(f) f()"), [0]);
    assert_eq!(scores("list(f=function() f())"), [0]);
    assert_eq!(scores("f <- function() function() f()"), [0, 0]);
}

#[test]
fn recall_shares_the_direct_recursion_charge_in_explicit_functions() {
    for expr in [
        "function(n) Recall(n-1)",
        "function(n) base::Recall(n-1)",
        "f <- function(n) { Recall(n-1); f(n-2) }",
        "f <- function(n) { f(n-1); Recall(n-2) }",
        "function(Recall) base::Recall(1)",
    ] {
        assert_eq!(scores(expr), [1], "{expr}");
    }
    assert_eq!(scores("function(n) Recall(if (a) n-1 else n-2)"), [3]);
    assert_eq!(scores("function(Recall) Recall(1)"), [0]);
    assert_eq!(scores("function() { Recall <- identity; Recall(1) }"), [0]);
    assert_eq!(scores("function() quote(Recall(1))"), [0]);
    assert_eq!(scores("function() other::Recall(1)"), [0]);
    assert_eq!(scores("function() function() Recall(1)"), [0, 1]);
    assert_eq!(scores("Recall(if (x) 1)"), [1]);
}

#[test]
fn named_handlers_are_decisions_and_explicit_closures_reset_depth() {
    let source = "f <- function() if (x) tryCatch(expr = go(), error = function(e) if (a) 1, warning = warn, finally = done())";
    assert_eq!(scores(source), [5, 1]);
}

#[test]
fn shiny_expressions_versus_explicit_callbacks_and_r6_methods() {
    let regions = analyze(
        "server <- function() {
           shiny::observeEvent(input$x, { if(x) update() })
           lapply(xs, function(y) if(y) go())
         }
         Account <- R6::R6Class('Account',public=list(get=function() if(active) value))",
    )
    .unwrap();
    let actual: Vec<_> = regions.iter().map(|r| (r.name.as_str(), r.score)).collect();
    assert_eq!(
        actual,
        [
            ("server", 0),
            ("<observeEvent>", 1),
            ("<anonymous>", 1),
            ("Account$get", 1)
        ]
    );
}

#[test]
fn span_and_nesting_describe_the_region_without_adding_charges() {
    let source = "# lead\r\nf <- function() {\r\n  # details\r\n  for (x in xs) {
      if (x) a else if (y) ifelse(ok, a, b)
      g <- function() a && b
    }
}\n";
    let regions = analyze(source).unwrap();
    let outer = &regions[0];
    assert_eq!((outer.lines, outer.max_depth, outer.score), (7, 3, 7));
    let point = &outer.contributions[3];
    assert_eq!((point.depth, point.parent), (2, Some("else if")));
    assert_eq!((regions[1].lines, regions[1].max_depth), (1, 0));
    let long = format!("f <- function() {{\n{}42\n}}", "  x <- 1\n".repeat(300));
    let flat = &analyze(&long).unwrap()[0];
    assert_eq!((flat.lines, flat.max_depth, flat.score), (303, 0, 0));
}

#[test]
fn long_unicode_lines_still_show_the_scored_token() {
    let source = format!("f <- function(x) {{ '{}'; if (x) 1 }}", "é".repeat(180));
    let regions = analyze(&source).unwrap();
    let line = &regions[0].contributions[0].excerpt;
    assert!(line.starts_with('…'));
    assert!(line.contains("if (x)"));
    assert!(line.chars().count() <= 100);
}

#[test]
fn short_lines_keep_the_call_name_even_when_the_decision_is_near_the_end() {
    let source = "lapply(x1, function(x) if (x) if (x) if (x) if (x) if (x) if (x) 1)";
    let regions = analyze(source).unwrap();
    let points = &regions[0].contributions;
    assert_eq!(points.len(), 6);
    assert!(points.iter().all(|p| p.excerpt == source));
}

#[test]
fn pipes_supply_the_test_or_the_explicitly_selected_arm() {
    for source in [
        "x |> ifelse(ifelse(y, 1, 2), 3)",
        "x %>% ifelse(ifelse(y, 1, 2), 3)",
        "x %>% ifelse(., ifelse(y, 1, 2), 3)",
        "x |> dplyr::if_else(false=3, true=ifelse(y, 1, 2))",
        "x |> switch(ifelse(y, 1, 2), 3)",
        "ifelse(y,1,2) |> ifelse(test=x, yes=_, no=3)",
        "ifelse(y,1,2) |> ifelse(test=x, no=3)",
        "x |> ifelse(test=_, yes=ifelse(y, 1, 2), no=3)",
        "ifelse(y,1,2) %>% ifelse(x, ., .)",
    ] {
        assert_eq!(scores(source), [3], "{source}");
    }
    assert_eq!(scores("ifelse(x,1,2) |> ifelse(1,2)"), [2]);
    assert_eq!(scores("x |> ifelse(ifelse(y,1,2),0) |> print()"), [3]);
    assert!(scores("ifelse(x,1,2) |> quote()").is_empty());
}

#[test]
fn data_table_vector_choices_have_the_same_branch_cost_as_base_r() {
    let source = "f <- function(x) ifelse(x,1,ifelse(x,2,ifelse(x,3,ifelse(x,4,ifelse(x,5,ifelse(x,6,7))))))";
    for call in ["fifelse", "data.table::fifelse"] {
        assert_eq!(scores(&source.replace("ifelse", call)), [21]);
    }
    assert_eq!(
        scores("fifelse(na=if(x) 1, test=if(y) z, yes=1, no=2)"),
        [4]
    );
    assert_eq!(scores("x |> data.table::fifelse(ifelse(y,1,0), 2)"), [3]);
    assert_eq!(scores("function(fifelse) fifelse(x,1,2)"), [0]);
    assert_eq!(scores("function() other::fifelse(x,1,2)"), [0]);
}

#[test]
fn s3_s4_and_s7_methods_and_validators_get_distinct_names() {
    let regions = analyze(include_str!("fixtures/methods.R")).unwrap();
    let actual: Vec<_> = regions.iter().map(|r| (r.name.as_str(), r.score)).collect();
    assert_eq!(
        actual,
        [
            ("describe3", 0),
            ("describe3.record", 2),
            (r#"setGeneric("describe4")"#, 0),
            (r#"setMethod("describe4", signature(x = "Record4"))"#, 2),
            (r#""Record7" validator"#, 1),
            ("S7::method(describe7, Record7)", 2),
            ("S7::method(combine7, list(Record7, S7::class_double))", 2)
        ]
    );
    let s3 = analyze("registerS3method('plot', 'obj', function(x) if(x) 1)").unwrap();
    assert_eq!(s3[0].name, "registerS3method('plot', 'obj')");
}

#[test]
fn s7_property_hooks_are_scored_independently() {
    let regions = analyze(
        "list(a = S7::new_property(getter = function(self) if (x) 1),
        b = new_property(validator = function(value) if (!ok) 'invalid'))",
    )
    .unwrap();
    assert_eq!(regions[0].name, "a getter");
    assert_eq!(regions[1].name, "b validator");
    assert!(regions.iter().all(|r| r.score == 1));
}

#[test]
fn search_and_selection_formulas_have_the_same_owner_as_functions() {
    for expr in [
        "purrr::detect_index(xs, PRED)",
        "xs |> detect_index(.f = (PRED))",
        "select(df, tidyselect::where(fn = PRED))",
        "dplyr::where(PRED)",
        "df %>% dplyr::rename_with(.fn = PRED)",
    ] {
        for predicate in ["~ if (.x) a else b", "function(.x) if (.x) a else b"] {
            let code = format!(
                "f <- function() if (ready) {}",
                expr.replace("PRED", predicate)
            );
            let r = analyze(&code).unwrap();
            assert_eq!(r.len(), 2, "{code}");
            assert_eq!((r[0].score, r[1].score), (1, 2), "{code}");
            assert_eq!(r[1].unit, knalr::UnitKind::Callback);
            assert_eq!(r[1].enclosing, Some(r[0].at));
        }
    }
    let r = analyze("f <- function() left_join(x, rename_with(y, ~ if (.x) a else b))").unwrap();
    assert_eq!(
        (r[0].transformation_branches, r[0].score, r[1].score),
        (1, 0, 2)
    );
    for expr in [
        "other::where(~if (x) a)",
        "where(~if (x) a)",
        "rename_with(df, identity, .cols = ~if (x) a)",
        "lm(y ~ if (x) a)",
    ] {
        assert_eq!(scores(&format!("function(where) if (ready) {expr}")), [3]);
    }
}

#[test]
fn map_formulas_reset_depth_only_in_known_callback_slots() {
    for source in [
        "purrr::map(xs, ~ if (x) if(y) 1)",
        "map_int(.f=~ if(x) if(y) 1, .x=xs)",
        "xs |> purrr::map(~ if(x) if(y) 1)",
        "xs %>% map2(ys, ~ if(x) if(y) 1)",
        "pmap(.l=xs, .f=~ if(x) if(y) 1)",
        "map(xs, function(x) if(x) if(y) 1)",
        r"map(xs, \(x) if(x) if(y) 1)",
    ] {
        assert_eq!(
            scores(&format!("f <- function() if (a) {source}")),
            [1, 3],
            "{source}"
        );
    }
    for source in [
        "other::map(xs, ~ if(x) 1)",
        "lm(y ~ if(x) 1)",
        "map(~ if(x) 1, foo)",
        "map(xs, y ~ if(x) 1)",
    ] {
        assert_eq!(
            scores(&format!("f <- function() if (a) {source}")),
            [3],
            "{source}"
        );
    }
    assert_eq!(scores("function(map) if (a) map(xs, ~ if(x) 1)"), [3]);
}

#[test]
fn shiny_splits_only_deferred_arguments_and_keeps_each_gate() {
    let source = "server <- function(input) {
        observeEvent(input$a, if (x) if(y) if(z) save())
        observeEvent(handlerExpr = if (x) if(y) if(z) load(), eventExpr = input$b)
        shiny::observeEvent(input$c, if (x) if(y) if(z) reset())
    }";
    assert_eq!(scores(source), [0, 6, 6, 6]);
    assert_eq!(
        scores("f <- function() if (a) shiny::eventReactive(if (e) x, if(x) y)"),
        [3, 1]
    );
    assert_eq!(
        scores("f <- function() if (a) renderPlot(width=if(x) 1, expr=if(y) z)"),
        [3, 1]
    );
    assert_eq!(
        scores("f <- function() reactive({ if (x) observe(if(y) z) })"),
        [0, 1, 1]
    );
    assert_eq!(scores("f <- function() other::reactive(if(x) y)"), [1]);
    assert_eq!(scores("f <- function(observe) observe(if(x) y)"), [1]);
    assert_eq!(
        scores(
            "moduleServer(id,function(input,output,session) {
        output$x <- renderUI({ if(a) if(b) if(c) if(d) if(e) if(f) 1 })
    })"
        ),
        [0, 21]
    );
}

#[test]
fn vector_masks_only_cost_points_when_they_mix_operators() {
    for (expr, score) in [
        ("x & y & z", 0),
        ("x | y", 0),
        ("x & (y | z) & w", 3),
        ("a & b | c & d | e & f", 5),
        ("x & test(a | b)", 0),
        ("a & !(b | c)", 2),
        ("!(a & b) | c", 2),
        ("a & !(b & c)", 0),
        ("filter(df, a, !(b | c))", 2),
        ("filter(df, a, !!(b | c))", 0),
        ("a & !any(b | c)", 0),
        ("a && !(b && c)", 2),
        ("x & y && a | b", 1),
        ("df |> dplyr::filter((a & b | c) & (d | e & f))", 5),
        ("case_when(a & b ~ 1, a | c ~ 2)", 0),
        ("case_when(a & (b | c) ~ 1, d | e ~ 2)", 2),
    ] {
        let regions = analyze(&format!("f <- function() {expr}")).unwrap();
        assert_eq!(
            (regions[0].score, regions[0].max_depth),
            (score, 0),
            "{expr}"
        );
    }
}

#[test]
fn captures_skip_stored_syntax_but_immediate_evaluation_counts_once() {
    for call in [
        "rlang::expr(if (a) x)",
        "quo(if (a) x)",
        "exprs(if(a) x, if(b) y)",
        "rlang::quos(if (a) x)",
        "eval(quote(quote(if (a) x)))",
        "eval(expr = x, envir = quote(if (a) y))",
        "eval(alist(a = if (a) 1))",
    ] {
        assert_eq!(scores(&format!("f <- function() {call}")), [0], "{call}");
    }
    for call in [
        "eval(quote(if (a) x))",
        "eval.parent((base::quote(if (a) x)))",
        "quote(if (a) x) |> eval()",
        "base::eval(expression(if(a) x))",
        "rlang::eval_tidy(rlang::expr(if (a) x))",
        "eval_tidy(quo(if (a) x))",
        "eval(envir = e, expr = substitute(if(a) x))",
        "other::expr(if(a) x)",
        "rlang::expr(if(a) !!(if(b) z))",
        "rlang::expr(f(!!!(if(b) z)))",
    ] {
        assert_eq!(scores(&format!("f <- function() {call}")), [1], "{call}");
    }
    assert_eq!(
        scores("f <- function() eval(substitute(function() if(x) 1))"),
        [0, 1]
    );
    assert_eq!(scores("f <- function(eval) eval(quote(if(x) 1))"), [0]);
    assert_eq!(scores("f <- function(expr) expr(if(x) 1)"), [1]);
}

#[test]
fn evaluated_rlang_injections_belong_to_the_builder_once() {
    for template in [
        "rlang::expr(if (a) !!(if (b) 1 else 2) else 3)",
        "quo(if (a) list(!!!(if (b) xs else ys)) else 3)",
    ] {
        assert_eq!(scores(&format!("function() {template}")), [2]);
        let code = format!("function() {template} |> rlang::eval_tidy()");
        let r = analyze(&code).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].score, r[0].max_depth), (4, 1));
        assert!(r[0].contributions.iter().all(|p| p.depth == 0));
    }
    assert_eq!(
        scores("function() eval_tidy(expr(function() if(a) !!(if(b) x else y)))"),
        [2, 1]
    );
    assert_eq!(
        scores("function() eval_tidy(expr(quote(!!(if(b) x))))"),
        [1]
    );
    assert_eq!(scores("function() eval_tidy(expr(expr(!!(if(b) x))))"), [1]);
    assert_eq!(scores("function() eval(quote(if(a) !!(if(b) x)))"), [3]);
}

#[test]
fn testthat_scores_each_body_and_keeps_setup_and_descriptions_in_the_caller() {
    let source = r#"if (setup) init()
        test_that("imports rows", { if (x) if (y) check() })
        testthat::test_that(code = { if (x) check() }, desc = "empty files")
        test_that(if (tag) a else b, { helper <- function() if (z) 1 })"#;
    let regions = analyze(source).unwrap();
    let actual: Vec<_> = regions.iter().map(|r| (r.name.as_str(), r.score)).collect();
    assert_eq!(
        actual,
        [
            ("<script>", 3),
            (r#"test_that("imports rows")"#, 3),
            (r#"test_that("empty files")"#, 1),
            ("<test_that>", 0),
            ("helper", 1)
        ]
    );
    assert_eq!(regions[4].enclosing, Some(regions[3].at));
    assert_eq!(scores("function(test_that) test_that('a', if (x) 1)"), [1]);
    assert_eq!(scores("function() other::test_that('a', if (x) 1)"), [1]);
    assert_eq!(
        scores("test_that('outer', if (a) test_that('inner', if (b) 1))"),
        [1, 1]
    );
}

#[test]
fn widget_outputs_score_only_the_render_expression_and_name_static_targets() {
    for call in [
        "renderText",
        "DT::renderDT",
        "DT::renderDataTable",
        "plotly::renderPlotly",
        "leaflet::renderLeaflet",
    ] {
        let code = format!(
            "server <- function() if (ready) output$view <- {call}(env=if (a) e, expr=if (b) x)"
        );
        let regions = analyze(&code).unwrap();
        assert_eq!(regions[0].score, 3, "{call}");
        assert_eq!(regions[1].score, 1, "{call}");
        assert!(regions[1].name.starts_with("output$view <"));
    }
    let regions =
        analyze("output[['total']] <- renderDT(if(x) y)\noutput[[id]] <- renderPlotly(if(x) y)")
            .unwrap();
    assert_eq!(regions[0].name, "output[['total']] <renderDT>");
    assert_eq!(regions[1].name, "<renderPlotly>");
    assert_eq!(scores("function() other::renderDT(if (x) y)"), [1]);
    assert_eq!(scores("function(renderPlotly) renderPlotly(if (x) y)"), [1]);
    assert_eq!(scores("function() renderSomething(if (x) y)"), [1]);
}

#[test]
fn parentheses_preserve_callback_boundaries_and_case_results() {
    for arg in [
        "~ if(a) if(b) if(c) if(d) if(e) .x",
        "((~ if(a) if(b) if(c) if(d) if(e) .x))",
    ] {
        let source = format!("f <- function(xs) if (length(xs)) purrr::map(xs, {arg})");
        let r = analyze(&source).unwrap();
        assert_eq!((r[0].score, r[1].score, r[1].max_depth), (1, 15, 5));
        assert_eq!(r[1].callback.as_deref(), Some("purrr::map"));
    }
    let named = analyze("across(cols, (list(trim = (~ if(ok) .x))))").unwrap();
    assert_eq!(named[0].name, "trim");
    assert_eq!(scores("case_when((a ~ ifelse(b, 1, 0)))"), [2]);
    assert_eq!(scores("case_when((a ~ (b || c)))"), [1]);
    assert_eq!(scores("function() lm((y ~ (x || site)))"), [0]);
}

#[test]
fn formula_callbacks_match_functions_in_column_and_list_operations() {
    for call in [
        "dplyr::across(cols, BODY)",
        "if_all(.fns=BODY, .cols=cols)",
        "if_any(cols, BODY)",
        "xs |> purrr::reduce(BODY)",
        "accumulate(xs, BODY)",
        "xs %>% map_at(1, BODY)",
        "purrr::modify(xs, BODY)",
        "xs |> purrr::modify2(ys, BODY)",
        "purrr::modify_in(.f=BODY, .where=1, .x=xs)",
        "imodify(xs, BODY)",
        "head_while(.p=BODY, .x=xs)",
        "purrr::tail_while(xs, BODY)",
        "xs |> stringr::str_replace('a', BODY)",
        "str_replace_all(replacement=BODY, pattern='a', string=xs)",
        "keep(.p=BODY, .x=xs)",
        "discard(xs, BODY)",
        "detect(.f=BODY, .x=xs)",
        "every(xs, BODY)",
        "some(xs, BODY)",
    ] {
        for body in ["~ if(ok) 1 else 2", r"\(x) if(ok) 1 else 2"] {
            let code = format!("f <- function() if (ready) {}", call.replace("BODY", body));
            assert_eq!(scores(&code), [1, 2], "{code}");
        }
    }
    let rules = analyze("across(cols, list(lo=~ if(x) y, hi=~ if(x) if(y) z))").unwrap();
    assert_eq!(rules[0].name, "lo");
    assert_eq!(rules[1].name, "hi");
    assert_eq!(
        scores("if(a) map_if(xs, ~ if(b) c, ~ if(d) e, .else=~ if(f) g)"),
        [1, 1, 1, 1]
    );
    assert_eq!(
        scores("modify_if(.f=~ if(d) e, .x=xs, .p=~ if(b) c)"),
        [1, 1]
    );

    for call in [
        "other::across(cols, ~ if(x) y)",
        "across(~ if(x) y, mean)",
        "across(cols, mean, .names=~ if(x) y)",
        "reduce(xs, sum, .init=~ if(x) y)",
        "map_at(xs, ~ if(x) y, sum)",
        "modify_in(xs, ~ if(x) y, sum)",
        "str_replace_all(xs, ~ if(x) y, replacement='a')",
        "other::modify2(xs, ys, ~ if(x) y)",
        "keep(xs, x ~ if(x) y)",
    ] {
        assert_eq!(scores(&format!("if(a) {call}")), [3], "{call}");
    }
    assert_eq!(
        scores("function(across) if(a) across(cols, ~ if(x) y)"),
        [3]
    );
}

#[test]
fn piped_predicates_join_the_mask_at_the_pipe_token() {
    for pipe in ["|>", "%>%"] {
        let expr = format!("a {pipe} dplyr::when_all(b | c, d, na_rm = TRUE)");
        let r = analyze(&expr).unwrap();
        let points = &r[0].contributions;
        assert_eq!(r[0].score, 3);
        assert_eq!((points[0].kind, points[0].at.column), ("implicit &", 3));
        assert_eq!(points[2].kind, "implicit &");
        let r = analyze(&format!("(a & b) {pipe} when_any(c)")).unwrap();
        assert_eq!(r[0].score, 2);
        assert_eq!(r[0].contributions[1].kind, "implicit |");
        assert!(scores(&format!("df {pipe} filter(a | b)")).is_empty());
        assert_eq!(scores(&format!("a {pipe} when_all(when_any(b, c))")), [2]);
    }
}

#[test]
fn dplyr_conditions_use_the_same_runs_as_explicit_masks() {
    for expr in [
        "active & (staff | invited)",
        "dplyr::filter(df, active, staff | invited)",
        "filter(staff | invited, .data = df, active)",
        "df |> filter_out(active, when_any(staff, invited))",
        "df %>% dplyr::filter(., active, staff | invited, .by = group)",
        "when_all(active, dplyr::when_any(staff, invited))",
        "active & when_any(staff, invited, na_rm = TRUE)",
        "when_all(staff, invited) | active",
        "when_any(staff & active, invited)",
    ] {
        assert_eq!(scores(expr), [2], "{expr}");
    }
    for expr in [
        "filter(df, a, b & c)",
        "df |> filter(a | b, .by = group, .preserve = TRUE)",
        "filter(df, a, .by = b | c)",
        "when_any(a & b, size = 1, na_rm = TRUE)",
        "when_all(a, b, c)",
        "when_any(a, b | c)",
        "stats::filter(df, a, b | c)",
        "other::filter(df, a, b | c)",
        "filter(df, a, other::when_any(b, c))",
        "filter(df, a, any(b | c))",
    ] {
        assert_eq!(scores(&format!("function() {expr}")), [0], "{expr}");
    }
    assert_eq!(scores("function(filter) filter(df, a, b | c)"), [0]);
    assert_eq!(scores("function(when_all) when_all(a, b | c)"), [0]);
    assert_eq!(scores("filter(df, a & b, c | d, e)"), [3]);
    let regions = analyze("filter(df, a, when_any(b, c))").unwrap();
    let ops = &regions[0].contributions;
    assert_eq!((ops[0].kind, ops[0].at.column), ("implicit &", 13));
    assert_eq!((ops[1].kind, ops[1].at.column), ("implicit |", 25));
    assert_eq!(regions[0].max_depth, 0);
}

#[test]
fn column_masks_join_the_outer_run_only_for_explicit_multiple_columns() {
    let rows = analyze("filter(d, a, if_any(c(b,c), ~ if (.x) 1 else 0))").unwrap();
    assert_eq!((rows[0].score, rows[1].score), (2, 2));
    let ops = &rows[0].contributions;
    assert_eq!((ops[0].kind, ops[1].kind), ("implicit &", "implicit |"));
    assert_eq!(ops[1].at.column, 24);
    for (expr, expected) in [
        (
            "d |> filter(a, dplyr::if_any(.fns=is.na, .cols=c('b','c')))",
            2,
        ),
        ("if_all(c(a,b,c)) | d", 2),
        ("if_any(c(a,b)) | c", 0),
        ("when_any(a, if_all(c(x,y)), b)", 3),
        ("a & !if_any(c(b,c))", 2),
        ("a & if_any(c(b))", 0),
        ("a & if_any(c(b,b))", 0),
        ("a & if_any(c(b,starts_with('z')))", 0),
        ("a & if_any(everything())", 0),
        ("a & other::if_any(c(b,c))", 0),
        ("a & across(c(b,c))", 0),
    ] {
        assert_eq!(
            scores(&format!("f <- function() {expr}")),
            [expected],
            "{expr}"
        );
    }
    assert_eq!(scores("function(if_any) a & if_any(c(b,c))"), [0]);
}

#[test]
fn tables_nested_in_vector_results_keep_the_inner_choice_cost() {
    for expr in [
        "ifelse(a, case_when(b ~ 1, !b ~ 0, .default = NA_real_), 0)",
        "a |> if_else(1, round(fcase(b, 1, default = 0)))",
        "data.table::fifelse(a, 1, 0, na = replace_when(x, b ~ 0))",
    ] {
        let r = analyze(expr).unwrap();
        assert_eq!((r[0].score, r[0].max_depth), (3, 2), "{expr}");
        assert_eq!(
            r[0].contributions[1].parent_at,
            Some(r[0].contributions[0].at)
        );
    }
    assert_eq!(scores("ifelse(case_when(a ~ b), c, d)"), [1]);
    assert_eq!(scores("if (a) case_when(b ~ 1)"), [1]);
    assert_eq!(scores("ifelse(a, other::case_when(b ~ 1), 0)"), [1]);
}

#[test]
fn flat_tables_are_free_and_decisions_in_their_results_are_nested() {
    for expr in [
        "case_when(a ~ 1, b ~ 2, c ~ 3, .default=4)",
        "dplyr::replace_when(x, a ~ 1, b ~ 2)",
        "data.table::fcase(a, 1, b, 2, default=3)",
    ] {
        assert_eq!(scores(&format!("function() {expr}")), [0], "{expr}");
    }
    for expr in [
        "case_when(a ~ if_else(b, 1, 2))",
        "case_when(a ~ 1, .default = dplyr::case_when(b ~ 2))",
        "x |> replace_when(a ~ data.table::fcase(b, 1, c, 2))",
        "dplyr::replace_when(a ~ ifelse(b, 1, 2), x=x)",
        "data.table::fcase(a, 1, b, ifelse(c, 1, 2))",
        "fcase(a, 1, default=case_when(b ~ 2))",
        "data.table::fcase(a=x,b=ifelse(x,1,0))",
        "fcase(first=x,default=0,ifelse(x,1,0))",
    ] {
        assert_eq!(scores(expr), [2], "{expr}");
    }
    let regions = analyze("case_when(a ~ case_when(b ~ ifelse(c, x, y)))").unwrap();
    let points = &regions[0].contributions;
    assert_eq!(regions[0].score, 5);
    assert_eq!(points[0].kind, "case_when");
    assert_eq!(points[0].parent_at.unwrap().column, 1);
    assert_eq!(points[1].parent_at, Some(points[0].at));
    assert_eq!(scores("case_when(ifelse(a,b,c) ~ 1, .size=if(x) n)"), [2]);
    assert_eq!(scores("fcase(ifelse(a,b,c), 1, default=if(x) n)"), [3]);
    assert_eq!(scores("other::case_when(a ~ ifelse(b,x,y))"), [1]);
    assert_eq!(
        scores("function(case_when) case_when(a ~ ifelse(b,x,y))"),
        [1]
    );
    assert_eq!(scores("case_when(a ~ function() if(b) x)"), [1]);
}

#[test]
fn condition_handlers_share_a_cost_but_only_trycatch_has_a_finally_argument() {
    for call in ["tryCatch", "rlang::try_fetch", "base::withCallingHandlers"] {
        let code =
            format!("if(a) {call}(expr=read(), error=handle, warning=function(w) if(x) log(w))");
        assert_eq!(scores(&code), [5, 1], "{call}");
    }
    assert_eq!(scores("read() |> try_fetch(error = recover)"), [1]);
    assert_eq!(scores("tryCatch(x, finally = if(a) done())"), [1]);
    assert_eq!(scores("try_fetch(x, finally = handle)"), [1]);
    assert_eq!(
        scores("function(try_fetch) try_fetch(x, error=handle)"),
        [0]
    );
    assert_eq!(
        scores("function() other::withCallingHandlers(x, warning=warn)"),
        [0]
    );
    let regions = analyze("withCallingHandlers(x, warning=log, message=log)").unwrap();
    assert!(
        regions[0]
            .contributions
            .iter()
            .all(|p| p.kind == "calling handler")
    );
}

#[test]
fn model_syntax_does_not_count_as_branching_but_conditions_still_do() {
    for model in [
        "lm(y ~ (a + b)^2 + I(x^2), data = df)",
        "stats::glm(y ~ a * b + offset(log(t)), family = poisson(), data = df)",
        "lme4::lmer(y ~ x + (x || site), data = df)",
        "lmer(y ~ x + (1 | site) + (0 + x | site), data = df)",
        "fit <- y ~ time + (1 + time || site) + (x || id)",
        "survival::coxph(Surv(time, status) ~ age + strata(site), data = df)",
    ] {
        assert_eq!(scores(&format!("function() {model}")), [0], "{model}");
    }
    for expr in [
        "if (a || b) fit()",
        "lm(y ~ I(a || b))",
        "lm(y ~ ifelse(a || b, x, z))",
        "lmer(y ~ x + (x || group), subset = a || b)",
        "case_when(x ~ (a || b))",
        "map(rows, ~ (.x || fallback))",
    ] {
        let regs = analyze(expr).unwrap();
        assert_eq!(
            regs.iter()
                .flat_map(|r| &r.contributions)
                .filter(|p| p.kind == "||")
                .count(),
            1,
            "{expr}"
        );
    }
}

#[test]
fn survey_formulas_select_variables_and_only_real_decisions_cost_points() {
    let source = "fit <- function(df) {
        d <- survey::svydesign(ids=~cluster, strata=~stratum, weights=~w, data=df)
        survey::svyby(~income, ~region + year, d, survey::svymean)
        survey::svyglm(y ~ age * sex, design=d, family=quasibinomial())
    }";
    assert_eq!(scores(source), [0]);
    assert_eq!(
        scores("function(d) svyglm(y ~ x, design=d, subset=ok & (a | b))"),
        [2]
    );
    assert_eq!(
        scores("function(d) svyby(~x, ~g, d, FUN=function(f, d) if(ok) svymean(f,d))"),
        [0, 1]
    );
}

#[test]
fn ggplot_layer_data_and_scale_callbacks_are_distinct_from_plot_specifications() {
    for call in [
        "geom_point(data = BODY)",
        "ggplot2::stat_summary(data = BODY, fun = mean)",
        "ggplot2::layer(geom = 'point', data = BODY)",
        "scale_colour_discrete(labels = BODY)",
        "ggplot2::scale_x_continuous(breaks = BODY)",
    ] {
        for body in ["~ if(ok) .x else NULL", r"\(.x) if(ok) .x else NULL"] {
            let code = format!(
                "plot <- function() if(show) p + {}",
                call.replace("BODY", body)
            );
            assert_eq!(scores(&code), [1, 2], "{code}");
        }
    }
    assert_eq!(
        scores("if(show) p + scale_y_continuous(labels=~ if(x) y, limits=~ if(z) a)"),
        [1, 1, 1]
    );
    for call in [
        "ggplot2::facet_wrap(~ if(x) y)",
        "geom_smooth(formula = y ~ if(x) z)",
        "stat_summary(mapping = ~ if(x) y)",
        "other::geom_point(data = ~ if(x) y)",
        "scale_x_continuous(name = ~ if(x) y)",
        "geom_point(data = y ~ if(x) z)",
    ] {
        assert_eq!(scores(&format!("if(show) {call}")), [3], "{call}");
    }
    assert_eq!(
        scores("function(geom_point) if(show) geom_point(data = ~ if(x) y)"),
        [3]
    );
    assert_eq!(
        scores(
            "function() ggplot(df, aes(x, y)) + geom_point() + geom_smooth(formula = y ~ x) + facet_grid(a ~ b)"
        ),
        [0]
    );
}

#[test]
fn group_and_mapper_formulas_reset_only_in_callback_slots() {
    for call in [
        "df |> dplyr::group_map(~ if(ok) .x)",
        "group_modify(.f=~ if(ok) .x, .data=df)",
        "group_walk(df, ~ if(ok) print(.y))",
        "rlang::as_function(x=~ if(ok) .x)",
        "purrr::as_mapper(~ if(ok) .x)",
        "purrr::safely(~ if(ok) read(.x))",
        "possibly(.f=~ if(ok) .x, otherwise=NULL)",
        "quietly(~ if(ok) .x)",
    ] {
        assert_eq!(scores(&format!("if(a) {call}")), [1, 1], "{call}");
    }
    for call in [
        "possibly(fn, otherwise=~ if(ok) .x)",
        "other::as_function(~ if(ok) .x)",
        "as_function(x ~ if(ok) .x)",
        "group_modify(~ if(ok) .x, f)",
    ] {
        assert_eq!(scores(&format!("if(a) {call}")), [3], "{call}");
    }
    assert_eq!(
        scores("function(as_mapper) if(a) as_mapper(~ if(ok) .x)"),
        [3]
    );
}

#[test]
fn describe_and_it_keep_tests_separate_without_claiming_statistical_summaries() {
    let source = r#"testthat::describe("validation", {
        if (x) prepare()
        it("checks input", { if(y) if(z) fail() })
        testthat::it(code={ if(a) check() }, description="handles missing")
        it("pending")
    })"#;
    let regions = analyze(source).unwrap();
    assert_eq!(
        regions
            .iter()
            .map(|r| (r.name.as_str(), r.score))
            .collect::<Vec<_>>(),
        [
            (r#"describe("validation")"#, 1),
            (r#"it("checks input")"#, 3),
            (r#"it("handles missing")"#, 1),
        ]
    );
    assert_eq!(regions[1].enclosing, Some(regions[0].at));
    assert_eq!(scores("function() if(ok) describe(df, if(a) x)"), [3]);
    assert_eq!(
        scores("function() if(ok) psych::describe('x', if(a) y)"),
        [3]
    );
    assert_eq!(scores("function(it) if(ok) it('name', if(a) y)"), [3]);
}

#[test]
fn shiny_renderers_keep_their_output_across_cache_and_event_pipes() {
    for pipe in ["|>", "%>%"] {
        let code = format!(
            "server <- function() if (ready) output$view <- renderPlot(if(x) plot(x)) {pipe}
                shiny::bindCache(if(key) input$x) {pipe} bindEvent(input$go)"
        );
        let regions = analyze(&code).unwrap();
        assert_eq!(regions[0].score, 3);
        assert_eq!(regions[1].name, "output$view <renderPlot>");
        assert_eq!(regions[1].score, 1);
    }
    let regions = analyze("output$x <- renderPlot(if(a) x) |> other::bindCache(key)").unwrap();
    assert_eq!(regions[0].name, "<renderPlot>");
}

#[test]
fn data_table_grouping_and_updates_are_free_but_real_decisions_count() {
    let source = "function(DT) {
        DT[active & !is.na(x), total := sum(x), by = group]
        DT[lookup, on = .(id), value := i.value]
        DT[, lapply(.SD, mean), by = group, .SDcols = cols]
    }";
    assert_eq!(scores(source), [0]);
    assert_eq!(scores("DT[active & (staff | invited), .N, by=team]"), [2]);
    assert_eq!(
        scores("DT[, band := fcase(ok, fifelse(new, 1, 2), default=0)]"),
        [2]
    );
    assert_eq!(
        scores("if(ready) DT[, lapply(.SD, function(x) if (all(is.na(x))) 0 else mean(x)), by=g]"),
        [1, 2]
    );
}

#[test]
fn generated_test_cases_keep_the_loop_and_computed_description_in_the_suite() {
    let source = r#"describe("visibility", {
        for (mode in modes) {
            it(paste("handles", if (mode) "x" else "y"), {
                if (ok) if (visible) check()
            })
        }
    })"#;
    let regions = analyze(source).unwrap();
    assert_eq!(regions[0].score, 4);
    assert_eq!(regions[1].name, "<it>");
    assert_eq!(regions[1].score, 3);
}

#[test]
fn enforce_r_pipe_formal_and_escape_restrictions() {
    for s in [
        "x |> f(_)",
        "x |> sqrt",
        "x |> _",
        "x <- _",
        "x |> f(a=_,b=_)",
        "x |> f(a=g(b=_))",
        "f <- function(x,x) x",
        r"x <- '\q'",
        "x |> if(y) 1 else 2",
    ] {
        assert!(analyze(s).unwrap_err().at.is_some(), "{s}");
    }
    for s in [
        "x |> f(a=_)",
        "x |> _[[1]]$key",
        "x |> _$key",
        "x |> f(a = y |> g(b=_))",
        r"x <- '\\q'",
        r"cat('\   (')",
        r#"r"(\q)""#,
        r"x |> (\(v) v)()",
    ] {
        assert!(analyze(s).is_ok(), "{s}");
    }
}

#[test]
fn parenthesized_callees_preserve_decisions_and_binding_lookup() {
    for s in ["(ifelse)(x,1,2)", "((base::ifelse))(x,1,2)"] {
        assert_eq!(
            scores(&format!("function(x) if(x) if(x) if(x) if(x) if(x) {s}")),
            [21]
        );
    }
    assert_eq!(scores("function(x) (quote)(if(x) 1)"), [0]);
    assert_eq!(scores("function(ifelse) (ifelse)(x,1,2)"), [0]);
    assert_eq!(scores("function() (purrr::map)(xs, ~ if(.x) 1)"), [0, 1]);
    assert_eq!(scores("(if(x) a else b)(if(y) 1)"), [3]);
    let r = analyze("(base::ifelse)(x,1,2)").unwrap();
    assert_eq!(r[0].contributions[0].at.column, 8);
}

#[test]
fn r6_visibility_slots_follow_positional_and_named_arguments() {
    for args in [
        "'A', list",
        "public=list",
        "classname='A', list",
        "'A',list(),list",
        "'A',list(),NULL,list",
    ] {
        let r = analyze(&format!(
            "R6::R6Class({args}(run=function(x) if(x) 1 else 2))"
        ))
        .unwrap();
        assert_eq!(r[0].unit, knalr::UnitKind::Method, "{args}");
        assert_eq!(
            r[0].name,
            if args == "public=list" {
                "run"
            } else {
                "A$run"
            }
        );
    }
    assert_eq!(
        analyze("other::R6Class('A',list(run=function() 1))").unwrap()[0].unit,
        knalr::UnitKind::Function
    );
}

#[test]
fn shiny_quoted_bodies_and_explicit_decorators_preserve_ownership() {
    for s in [
        "reactive(quote(if(x) 1 else 2),quoted=TRUE)",
        "shiny::renderText(quote(if(x) 1 else 2),quoted=TRUE)",
        "observeEvent(x,quote(if(x) 1 else 2),handler.quoted=TRUE)",
        "eventReactive(x,quote(if(x) 1 else 2),value.quoted=TRUE)",
    ] {
        assert_eq!(scores(s), [2], "{s}");
    }
    assert_eq!(
        scores("observeEvent(quote(if(x) 1), quote(if(y) 2), event.quoted=TRUE)"),
        [1, 0]
    );
    assert_eq!(scores("reactive(quote(if(x) 1),quoted=flag)"), [0]);
    let r =
        analyze("output$a <- bindEvent(shiny::bindCache(x=renderText(if(ok) 1), key),input$go)")
            .unwrap();
    assert_eq!(r[0].name, "output$a <renderText>");
    assert_eq!(
        analyze("output$a <- bindCache(other,renderText(1))").unwrap()[0].name,
        "<renderText>"
    );
}

#[test]
fn evaluation_formals_match_unique_prefixes_and_capture_options_run_now() {
    assert_eq!(scores("tryCatch(ex=if(x) 1,error=identity)"), [2]);
    assert_eq!(scores("tryCatch(expr=x,ex=identity,error=identity)"), [2]);
    assert_eq!(scores("eval(ex=quote(if(x) 1))"), [1]);
    assert_eq!(
        scores("eval(envir=quote(if(x) 1),ex=1)"),
        Vec::<usize>::new()
    );
    assert_eq!(
        scores("rlang::exprs(if(a) 1,.named=if(x) TRUE else FALSE)"),
        [2]
    );
}

#[test]
fn factory_returns_keep_the_function_limit() {
    for call in ["return", "base::return", "invisible", "identity"] {
        let r = analyze(&format!("function() {call}(function(x) if(x) 1)")).unwrap();
        assert_eq!(r[1].unit, knalr::UnitKind::Function);
    }
    let r = analyze("function(identity) identity(function(x) 1)").unwrap();
    assert_eq!(r[1].unit, knalr::UnitKind::Callback);
}

#[test]
fn mapper_variants_keep_formula_and_lambda_owners_equal() {
    for call in [
        "map_depth(x,1,",
        "modify_depth(x,.depth=1,.f=",
        "none(x,",
        "reduce2(x,y,",
        "accumulate2(x,y,",
        "map_df(x,",
        "imap_dfr(x,",
        "imap_dfc(x,",
        "map2_df(x,y,",
        "map2_dfr(x,y,",
        "map2_dfc(x,y,",
        "pmap_df(x,",
        "pmap_dfr(x,",
        "pmap_dfc(x,",
    ] {
        for body in ["~ if(.x) 1", "function(x) if(x) 1"] {
            let r = analyze(&format!("function(x) if(ok) purrr::{call}{body})")).unwrap();
            assert_eq!(r.len(), 2);
            assert_eq!(
                (r[0].score, r[1].score, r[1].unit),
                (1, 1, knalr::UnitKind::Callback)
            );
        }
    }
}

#[test]
fn unconditional_groups_share_bindings_and_quoted_names_can_recurse() {
    assert_eq!(
        scores("function(x) { { {quote <- identity} }; quote(if(x) 1 else 2) }"),
        [2]
    );
    assert_eq!(
        scores("function(x) {if(x) {quote <- identity}; quote(if(x) 1 else 2)}"),
        [1]
    );
    let r = analyze("'j' <- function(x) if(x>0) j(x-1)").unwrap();
    assert_eq!(r[0].name, "'j'");
    assert_eq!(r[0].score, 2);
}

#[test]
fn covered_case_thresholds_are_advisory_and_local_to_the_table() {
    for call in [
        "case_when(x>10 ~ 1, x>20 ~ 2)",
        "case_when(10 < x ~ 1, (20) <= x ~ 2)",
        "fcase(3 >= x,1,x<3,2)",
        "case_when(x>=10 ~ 1, 10 < (x) ~ 2)",
        "fcase(x<=3,1,x<3,2)",
        "replace_when(x,x>=1 ~ 2,x>1 ~ 3)",
    ] {
        let r = knalr::inventory(std::path::Path::new("x.R"), call)
            .unwrap()
            .unwrap();
        assert_eq!(r[0].score, 0);
        let overlap = r[0]
            .observations
            .iter()
            .find(|o| o.kind == "covered threshold")
            .unwrap();
        assert!(overlap.related_at.unwrap() < overlap.at);
    }
    for call in [
        "case_when(x>20 ~ 1,x>10 ~ 2)",
        "fcase(x<3,1,x<=3,2)",
        "case_when(x>1 ~ 1,y>2 ~ 2)",
        "case_when(20 < x ~ 1, x >= 20 ~ 2)",
        "case_when(10 < x ~ 1, x < 20 ~ 2)",
        "case_when(limit < x ~ 1, 20 < x ~ 2)",
    ] {
        let r = analyze(&format!("function(x) {call}")).unwrap();
        assert!(r[0].observations.iter().all(|o| o.kind == "case row"));
    }
}

#[test]
fn a_literal_true_covers_later_conditions_only_in_its_own_table() {
    let rows = analyze(
        "function(x) {
        case_when((TRUE) ~ 1, x == 2 ~ ifelse(a, 2, 3), is.na(x) ~ 4, .default = 5)
        case_when(x == 1 ~ 2, TRUE ~ 0)
        fcase(TRUE, 1, x == 2, 3)
        replace_when(x, T ~ 1, x == 2 ~ 3)
    }",
    )
    .unwrap();
    assert_eq!(rows[0].score, 2);
    let covered: Vec<_> = rows[0]
        .observations
        .iter()
        .filter(|o| o.kind == "covered row")
        .map(|o| (o.at.line, o.related_at.unwrap().line))
        .collect();
    assert_eq!(covered, [(2, 2), (2, 2), (4, 4)]);
}

#[test]
fn case_observations_distinguish_missing_inputs_and_fallbacks() {
    for call in [
        "case_when(x==0 ~ 1, is.na(x) ~ 2, TRUE ~ 3, .default=4)",
        "fcase(x==0,1,base::is.na(x),2,TRUE,3,default=4)",
    ] {
        let r = analyze(&format!("function(x) {call}")).unwrap();
        assert_eq!(r[0].score, 0);
        let rows = &r[0].observations;
        assert_eq!(
            rows.iter().map(|o| o.kind).collect::<Vec<_>>(),
            ["case row", "case is.na", "case TRUE", "case default"]
        );
        assert!(rows.iter().all(|o| o.related_at.unwrap().column == 13));
    }
}

#[test]
fn reactive_accesses_link_to_the_local_declaration_without_adding_points() {
    let code = "server <- function(input,output,session) {
      count <- shiny::reactiveVal(0)
      observeEvent(input$go, count(1))
      output$n <- renderText(count())
      observe(updateTextInput(session,'go'))
      function(count) count()
    }";
    let r = analyze(code).unwrap();
    assert!(r.iter().all(|region| region.score == 0));
    assert_eq!(r[0].observations[0].kind, "input read");
    assert_eq!(r[1].observations[0].kind, "reactive write");
    assert_eq!(r[2].observations[0].kind, "reactive read");
    assert_eq!(r[2].observations[0].related_at.unwrap().line, 2);
    assert_eq!(r[3].observations[0].name.as_deref(), Some("go"));
    assert!(r[4].observations.is_empty());
}

#[test]
fn data_context_and_recovery_observations_do_not_change_scoring() {
    let code = "function(x) {x |> group_by(g) |> left_join(y) |> ungroup(); DT[,a := 1]; on.exit(clean()); req(x); tryCatch(x,error=identity,warning=function(w) NULL)}";
    let r = analyze(code).unwrap();
    assert_eq!(r[0].score, 2);
    assert_eq!(
        r[0].observations.iter().map(|o| o.kind).collect::<Vec<_>>(),
        [
            "grouping",
            "join",
            "grouped input",
            "grouping",
            "in-place update",
            "cleanup",
            "validation",
            "handler reference",
            "inline handler"
        ]
    );
    let r =
        analyze("function(group_by){group_by(x,g); quote(req(x)); other::left_join(x,y)}").unwrap();
    assert!(r[0].observations.is_empty());
}

#[test]
fn explicit_exit_sites_are_descriptive_and_respect_capture() {
    let r = analyze("function(x){for(i in x){if(i) next; break}; quote(return(x)); return(x)}")
        .unwrap();
    assert_eq!(r[0].score, 3);
    assert_eq!(
        r[0].observations.iter().map(|o| o.kind).collect::<Vec<_>>(),
        ["next", "break", "return"]
    );
}

#[test]
fn grouping_links_are_limited_to_direct_recognised_consumers() {
    for call in [
        "x |> group_by(g) |> summarise(n=n())",
        "filter(dplyr::rowwise(x),ok)",
        "left_join(x, y=group_by(z,g))",
    ] {
        let r = analyze(&format!("function(x) {call}")).unwrap();
        let link = r[0]
            .observations
            .iter()
            .find(|o| o.kind == "grouped input")
            .unwrap();
        assert!(link.related_at.unwrap() < link.at);
    }
    let r = analyze("function(group_by){x |> group_by(g) |> filter(ok); x |> rowwise() |> custom() |> select(z)}").unwrap();
    assert!(r[0].observations.iter().all(|o| o.kind != "grouped input"));
}
