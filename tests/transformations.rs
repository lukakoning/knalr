use knalr::analyze;

fn measures(body: &str) -> (usize, usize, usize) {
    let source = format!("f <- function() {{\n{body}\n}}");
    let regions = analyze(&source).unwrap();
    let r = &regions[0];
    (r.score, r.transformation_branches, r.transformation_depth)
}

#[test]
fn local_grouping_does_not_flow_into_the_next_verb() {
    for expr in [
        "x |> summarise(n=n(), .by=c(team, year)) |> mutate(z=n)",
        "slice_head(x, by = c('team', 'year'))",
        "x |> dplyr::filter(ok, .by = c(team,year))",
        "DT[, .N, keyby = .(team, year)]",
    ] {
        let rows = analyze(&format!("function() {expr}")).unwrap();
        let r = &rows[0];
        assert_eq!(r.score, 0);
        assert_eq!(r.observations.len(), 1, "{expr}");
        assert_eq!(r.observations[0].kind, "local grouping");
        assert_eq!(r.observations[0].name.as_deref(), Some("team, year"));
    }
    let rows = analyze("function(mutate) { mutate(x, .by=g); other::summarise(x,.by=g); select(x,.by=g); left_join(x,y,by='id'); filter(d,ok,.by=NULL) }").unwrap();
    assert_eq!(rows[0].observations.len(), 1);
    assert_eq!(rows[0].observations[0].kind, "join");
}

#[test]
fn grouping_follows_preserving_steps_but_stops_at_uncertain_results() {
    let links = |body: &str| {
        let rows = analyze(&format!("function(x) {body}")).unwrap();
        assert_eq!(rows[0].score, 0, "{body}");
        rows[0]
            .observations
            .iter()
            .filter(|o| o.kind == "grouped input")
            .map(|o| (o.at.line, o.related_at.unwrap().line))
            .collect::<Vec<_>>()
    };
    for pipe in ["|>", "%>%"] {
        let src = [
            "x",
            "group_by(team)",
            "dplyr::filter(ok)",
            "mutate(rank = row_number())",
            "summarize(best = min(rank))",
            "mutate(x = best)",
        ]
        .join(&format!(" {pipe}\n"));
        assert_eq!(links(&src), [(3, 2), (4, 2), (5, 2)]);
    }
    assert_eq!(
        links("summarise(\n  arrange(\n    rowwise(x),\n    id),\n  n=n())"),
        [(4, 3), (5, 3)]
    );
    assert_eq!(
        links(
            "x |> group_by(g) |>\n  filter(ok) |>\n  group_by(h) |>\n  select(h, a) |>\n  slice_head(n=1)"
        ),
        [(2, 1), (3, 1), (4, 3), (5, 3)]
    );
    for stop in [
        "ungroup()",
        "group_by()",
        "custom()",
        "other::filter(ok)",
        "reframe(n=n())",
        "summarise(n=n(), .groups='keep')",
        "left_join(y)",
        "bind_rows(y)",
    ] {
        let src = format!("x |> group_by(g) |> filter(ok) |> {stop} |>\n  mutate(z=n())");
        assert!(links(&src).iter().all(|(line, _)| *line != 2), "{src}");
    }
    assert!(links("x |> group_by() |> mutate(n=n())").is_empty());
    assert!(links("x |> filter(ok, .by=g) |> mutate(n=n())").is_empty());
    assert!(links("{ tmp <- group_by(x,g); filter(tmp,ok) }").is_empty());
}

#[test]
fn functional_and_infix_table_updates_name_the_same_column() {
    for expr in [
        "DT[a>0, b := if (ok) 2 else 1, by=g]",
        "DT[a>0, `:=`(b = if (ok) 2 else 1), by=g]",
        "DT[by=g, j=(b := if(ok) 2 else 1)]",
    ] {
        let rows = analyze(expr).unwrap();
        assert_eq!(rows[0].score, 2);
        let notes = &rows[0].observations;
        assert_eq!(notes.len(), 2);
        let update = notes.iter().find(|o| o.kind == "in-place update").unwrap();
        assert_eq!(update.name.as_deref(), Some("DT[b]"));
    }
    let src = "function() {DT[, `:=`(a=1, b=2)]; DT[, (col) := value]; quote(DT[, a:=1]); f(`:=`(a=2)); DT[, other::`:=`(b=1)]}";
    let rows = analyze(src).unwrap();
    assert_eq!(
        rows[0]
            .observations
            .iter()
            .map(|o| o.name.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["DT[a, b]", "DT"]
    );
}

#[test]
fn chained_updates_keep_the_table_until_a_subset_can_change_it() {
    let rows = analyze(
        "function(DT) {
            (DT[, a := if (ok) 1 else 2, by=g])[
                , `:=`(b = a + 1), keyby=h][, c := b][, .N, by=x]
        }",
    )
    .unwrap();
    assert_eq!(rows[0].score, 2);
    let notes: Vec<_> = rows[0]
        .observations
        .iter()
        .map(|o| (o.kind, o.name.as_deref().unwrap(), o.at.line))
        .collect();
    assert_eq!(
        notes,
        [
            ("in-place update", "DT[a]", 2),
            ("local grouping", "g", 2),
            ("in-place update", "DT[b]", 3),
            ("local grouping", "h", 3),
            ("in-place update", "DT[c]", 3),
            ("local grouping", "x", 3),
        ]
    );
    for expr in [
        "DT[active][, a := 1]",
        "DT[, .(a)][, a := 1]",
        "copy(DT)[, a := 1]",
    ] {
        let rows = analyze(&format!("function() {expr}")).unwrap();
        assert!(rows[0].observations.is_empty(), "{expr}");
    }
}

#[test]
fn joins_follow_matched_table_arguments_across_spellings() {
    for expr in [
        "x |> left_join(y |> filter(active))",
        "x %>% dplyr::left_join(., y %>% dplyr::filter(active))",
        "left_join(x, filter(y, active))",
        "left_join(y = (filter(y, active)), x = x)",
        "filter(y, active) |> left_join(x = x, y = _)",
        "filter(y, active) %>% left_join(x = x, y = .)",
        "left_join(y |> filter_out(inactive), x = x)",
        "left_join(x, y |> rename(id = key), by = join_by(id))",
    ] {
        assert_eq!(measures(expr), (0, 1, 1), "{expr}");
    }
}

#[test]
fn only_prepared_table_inputs_create_branches() {
    for expr in [
        "x |> left_join(y) |> inner_join(z)",
        "x |> mutate(email = email |> trimws() |> tolower())",
        "left_join(x, y, by = select(keys, id))",
        "expect_equal(x |> count(id), y |> count(id))",
        "bind_rows(a, b, .id = select(x, id))",
        "bind_cols(a, select(b, id), .name_repair = select(x, id))",
        "other::left_join(x, select(y, id))",
        "left_join(x, other::select(y, id))",
        "left_join(x, custom(y |> filter(active)))",
        "quote(left_join(x, select(y, id)))",
        "left_join(x, y + select(z, id))",
    ] {
        assert_eq!(measures(expr), (0, 0, 0), "{expr}");
    }
    let chain = format!("x{}", " |> mutate(a = a + 1)".repeat(300));
    assert_eq!(measures(&chain), (0, 0, 0));
    for param in ["left_join", "select"] {
        let src = format!("f <- function({param}) left_join(x, select(y, id))");
        assert_eq!(analyze(&src).unwrap()[0].transformation_branches, 0);
    }
    let shadowed =
        analyze("f <- function(select) purrr::map(xs, ~ left_join(.x, select(y, id)))").unwrap();
    assert_eq!(shadowed[1].transformation_branches, 0);
    let explicit =
        analyze("f <- function(select) purrr::map(xs, ~ left_join(.x, dplyr::select(y, id)))")
            .unwrap();
    assert_eq!(explicit[1].transformation_branches, 1);
}

#[test]
fn prepared_joins_link_to_the_verb_that_produced_the_second_input() {
    let rows = analyze(
        "f <- function() {
        current <- y |> dplyr::filter(active)
        x |> dplyr::left_join(current)
        left_join(x, unknown(y))
    }",
    )
    .unwrap();
    let joins = &rows[0].observations;
    assert_eq!(joins[0].kind, "join");
    let prep = joins[0].related_at.unwrap();
    assert_eq!((prep.line, prep.column), (2, 32));
    assert_eq!(joins[1].related_at, None);
}

#[test]
fn aggregates_link_to_the_join_that_can_repeat_input_rows() {
    for expr in [
        "x |> left_join(y, by='id') |> summarise(n=n())",
        "x %>% dplyr::inner_join(y) %>% filter(ok) %>% group_by(g) %>% summarize(total=base::sum(value))",
        "summarise(avg=mean(value), .data=select(full_join(x,y), value))",
        "right_join(x, y, relationship='one-to-many') |> mutate(z=1) |> count(z)",
        "cross_join(x,y) |> add_count(g)",
        "tmp <- left_join(x,y); count(tmp)",
        "sum <- identity; left_join(x,y) |> summarise(total=base::sum(value))",
    ] {
        let rows = analyze(&format!("function(x,y) {{ {expr} }}")).unwrap();
        let r = &rows[0];
        assert_eq!((r.score, r.transformation_branches), (0, 0), "{expr}");
        let join = r.observations.iter().find(|o| o.kind == "join").unwrap();
        let aggregate = r
            .observations
            .iter()
            .find(|o| o.kind == "join aggregate")
            .expect(expr);
        assert_eq!(aggregate.related_at, Some(join.at), "{expr}");
        assert_eq!(r.review_notes(None).len(), 1);
    }
}

#[test]
fn join_links_stop_at_unknown_steps_and_respect_match_constraints() {
    let rows = analyze("test_that('join counts', { count(left_join(x, y)) })").unwrap();
    assert!(
        rows[0]
            .observations
            .iter()
            .any(|o| o.kind == "join aggregate")
    );
    assert!(rows[0].review_notes(None).is_empty());
    for expr in [
        "x |> semi_join(y) |> count()",
        "x |> anti_join(y) |> count()",
        "x |> nest_join(y) |> count()",
        "x |> left_join(y, relationship='many-to-one') |> count()",
        "x |> left_join(y, relationship='one-to-one') |> count()",
        "x |> inner_join(y, multiple='first') |> count()",
        "x |> left_join(y) |> distinct() |> count()",
        "x |> left_join(y) |> custom() |> count()",
        "x |> left_join(y) |> summarise(k=n_distinct(id)) |> count()",
        "x |> left_join(y) |> summarise(k=other::sum(value))",
        "x |> left_join(y) |> summarise(k=quote(sum(value)))",
        "sum <- identity; left_join(x,y) |> summarise(total=sum(value))",
        "function(n) left_join(x,y) |> summarise(size=n())",
        "x |> left_join(y); count(x)",
        "x |> left_join(count(y))",
        "tmp <- left_join(x, y); function() count(tmp)",
        "x |> other::left_join(y) |> count()",
        "x |> left_join(y) |> other::count()",
    ] {
        let rows = analyze(&format!("function(x,y) {{ {expr} }}")).unwrap();
        assert!(
            rows.iter()
                .flat_map(|r| &r.observations)
                .all(|o| o.kind != "join aggregate"),
            "{expr}"
        );
    }
}

#[test]
fn nested_and_successive_joins_have_different_peaks() {
    let nested = "x |> left_join(y |> inner_join(z |> select(id)) |> filter(active))";
    let serial = "x |> left_join(filter(y, active)) |> inner_join(select(z, id))";
    assert_eq!(measures(nested), (0, 2, 2));
    assert_eq!(measures(serial), (0, 2, 1));
    assert_eq!(measures(&format!("{nested}\n{serial}")), (0, 4, 2));
    assert_eq!(
        measures("x |> semi_join(filter(y, paid, shipped | collected))"),
        (2, 1, 1)
    );
}

#[test]
fn binds_continue_the_deepest_input_in_any_order() {
    for verb in ["bind_rows", "dplyr::bind_cols"] {
        for args in [
            "left_join(a, select(b, id)), count(c)",
            "count(c), left_join(a, select(b, id))",
        ] {
            assert_eq!(measures(&format!("{verb}({args})")), (0, 2, 1));
        }
    }
    assert_eq!(
        measures("bind_rows(left_join(a, count(b)), left_join(c, count(d)))"),
        (0, 3, 2)
    );
    assert_eq!(
        measures("count(a) |> bind_rows(b = count(b), c = count(c), .id = 'src')"),
        (0, 2, 1)
    );
    assert_eq!(
        measures("x %>% {bind_rows(filter(., a), filter(., !a))}"),
        (0, 1, 1)
    );
}

#[test]
fn adjacent_single_use_assignments_preserve_the_shape() {
    for body in [
        "tmp <- select(z, id)\nx |> left_join(y |> inner_join(tmp))",
        "y <- select(z, id)\nleft_join(x, inner_join(b, y = y))\nother$y",
        "tmp = (z |> select(id))\nnext_table <- inner_join(y, tmp)\nleft_join(x, next_table)",
        "tmp <- inner_join(y, select(z, id))\n# prepared above\nleft_join(x, tmp)",
    ] {
        assert_eq!(measures(body), (0, 2, 2), "{body}");
    }
    for body in [
        "tmp <- select(y, id)\nwork()\nleft_join(x, tmp)",
        "tmp <- select(y, id)\nleft_join(x, tmp)\nprint(tmp)",
        "tmp <- select(y, id)\nleft_join(tmp, tmp)",
        "tmp <- select(y, id)\nleft_join(x, tmp)\ntmp$id",
        "tmp <- select(y, id)\ntmp <- y\nleft_join(x, tmp)",
        "tmp <- select(y, id)\nf <- function() left_join(x, tmp)",
    ] {
        let regions = analyze(body).unwrap();
        assert!(
            regions.iter().all(|r| r.transformation_branches == 0),
            "{body}"
        );
    }
}

#[test]
fn branches_stay_in_their_script_callback_or_function() {
    let regions = analyze(
        "tmp <- select(y, id)\nleft_join(x, tmp)\nf <- function() purrr::map(xs, ~ left_join(.x, count(y)))",
    ).unwrap();
    assert_eq!(regions.len(), 3);
    assert_eq!(regions[0].name, "<script>");
    assert_eq!(regions[0].transformation_branches, 1);
    assert_eq!(regions[1].transformation_branches, 0);
    assert_eq!(regions[2].transformation_branches, 1);
    assert!(
        regions
            .iter()
            .all(|r| r.score == 0 && r.max_depth == 0 && r.contributions.is_empty())
    );
}

#[test]
fn quoted_names_and_shadowed_parameters_do_not_consume_tables() {
    for (tail, expected) in [
        ("quote(tmp)", 1),
        ("function(tmp) tmp", 1),
        ("function(other) tmp", 0),
        ("eval(quote(tmp))", 0),
    ] {
        let r = analyze(&format!(
            "f <- function(data) {{tmp <- filter(data,x); x <- left_join(other,tmp); {tail} }}"
        ))
        .unwrap();
        assert_eq!(r[0].transformation_branches, expected, "{tail}");
    }
}
