use knalr::{Position, analyze};

fn lines(sites: &[Position]) -> Vec<usize> {
    sites.iter().map(|p| p.line).collect()
}

#[test]
fn shared_fields_connect_the_observers_and_output_by_declaration() {
    let rows = analyze(
        r#"server <- function(input, output, session) {
    vals <- shiny::reactiveValues(keep = TRUE)
    output$plot <- renderPlot(plot(vals$keep, vals[["keep"]]))
    observeEvent(input$click, vals$keep <- !vals$keep)
    observeEvent(input[["brush"]], vals[['keep']] <- input$selected)
    observeEvent(input$reset, { TRUE -> vals$keep; vals$keep <- FALSE })
    observe(vals$other <- 2)
    }"#,
    )
    .unwrap();
    assert!(rows.iter().all(|r| r.score == 0));
    assert_eq!(rows[0].shared_state.len(), 1);
    let state = &rows[0].shared_state[0];
    assert_eq!(state.name, "vals$keep");
    assert_eq!(state.declared_at.line, 2);
    assert_eq!(lines(&state.writers), [4, 5, 6]);
    assert_eq!(lines(&state.readers), [3, 4]);
    assert_eq!(rows[0].observations[1].related_at, Some(rows[3].at));
    assert_eq!(rows[2].observations[0].kind, "reactive write");
    assert_eq!(rows[2].observations[1].kind, "isolated reactive read");
    assert_eq!(rows[3].observations[1].kind, "isolated input read");
}

#[test]
fn replacing_part_of_a_reactive_field_reads_and_writes_it() {
    for update in [
        "v$y[1] <- input$new",
        "input$new -> v[['y']][[1]]",
        "v$y$nested[1] <- input$new",
        "v$y <- replace(v$y, 1, input$new)",
    ] {
        let rows = analyze(&format!(
            "function() {{
            v <- reactiveValues(y = c(1,2))
            observeEvent(input$go, {update})
            observeEvent(input$reset, v$y <- c(1,2))
            renderText(sum(v$y))
        }}"
        ))
        .unwrap();
        assert!(rows.iter().all(|r| r.score == 0));
        assert_eq!(rows[0].shared_state.len(), 1, "{update}");
        let state = &rows[0].shared_state[0];
        assert_eq!(state.name, "v$y");
        assert_eq!(lines(&state.writers), [3, 4]);
        assert_eq!(lines(&state.readers), [3, 5]);
        assert!(
            rows[1]
                .observations
                .iter()
                .any(|o| o.kind == "isolated reactive read")
        );
    }

    let rows = analyze(
        "function() {
        v <- reactiveValues()
        observe(v$x <- 1)
        observe(a[v$x] <- 1)
        observe(print(v$x[1]))
        observe(v[[key]][1] <- 1)
    }",
    )
    .unwrap();
    assert!(rows[0].shared_state.is_empty());
}

#[test]
fn unrelated_fields_rebindings_and_computed_keys_stay_separate() {
    let rows = analyze(
        "function(){
        v <- reactiveValues()
        observe(v$x <- 1)
        observe(v$y <- 1)
        function(v) v$x <- 2
        observe(v[[key]] <- 1)
        quote(v$x <- 1)
        v <- reactiveValues()
        observe(v$x <- 1)
        v <- NULL
        observe(v$x <- 2)
    }",
    )
    .unwrap();
    assert!(rows.iter().all(|r| r.shared_state.is_empty()));
    assert_eq!(rows.iter().flat_map(|r| &r.observations).count(), 3);
    for src in [
        "function(reactiveValues) {v <- reactiveValues(); v$x}",
        "function(){v <- other::reactiveValues(); v$x}",
    ] {
        assert!(analyze(src).unwrap()[0].observations.is_empty());
    }
}

#[test]
fn bind_event_links_triggers_and_isolates_only_the_deferred_body() {
    for expr in [
        "observeEvent(input$go, if (v()) input$value)",
        "shiny::bindEvent(x = observe(if (v()) input$value), input$go)",
        "reactive(if (v()) input$value) |> bindEvent(input$go)",
        "renderText(if (v()) input$value) %>% shiny::bindEvent(input$go)",
        "bindEvent(bindCache(reactive(if (v()) input$value), key), input$go)",
    ] {
        let rows = analyze(&format!("function() {{ v <- reactiveVal(TRUE); {expr} }}")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].score, rows[1].score), (0, 1));
        let event = &rows[0].observations[0];
        assert_eq!(event.name.as_deref(), Some("go"));
        assert_eq!(event.related_at, Some(rows[1].at), "{expr}");
        assert_eq!(rows[1].observations[0].kind, "isolated reactive read");
        assert_eq!(rows[1].observations[1].kind, "isolated input read");
    }

    let rows = analyze(
        "function() {
        v <- reactiveVal(1)
        reactive(input$value) |> bindCache(input$key) |>
            bindEvent(v(), input$go, input$reset, ignoreInit = input$option)
    }",
    )
    .unwrap();
    let parent = &rows[0].observations;
    assert_eq!(parent[0].related_at, None);
    assert_eq!(parent[1].kind, "reactive trigger");
    assert_eq!(parent[2].related_at, Some(rows[1].at));
    assert_eq!(parent[3].related_at, Some(rows[1].at));
    assert_eq!(parent[4].related_at, None);
    assert_eq!(rows[1].observations[0].kind, "isolated input read");
}

#[test]
fn unknown_and_shadowed_wrappers_do_not_change_shiny_reads() {
    for code in [
        "function(bindEvent) bindEvent(observe(input$x), input$go)",
        "function() { bindEvent <- identity; observe(input$x) |> bindEvent(input$go) }",
        "function() other::bindEvent(reactive(input$x), input$go)",
        "function() bindEvent(other::bindCache(reactive(input$x), key), input$go)",
        "function() bindEvent(helper(reactive(input$x)), input$go)",
    ] {
        let rows = analyze(code).unwrap();
        assert_eq!(rows[0].observations[0].related_at, None, "{code}");
        assert_eq!(rows[1].observations[0].kind, "input read", "{code}");
    }
}

#[test]
fn reactive_values_distinguish_event_expressions_and_isolated_reads() {
    let rows = analyze(
        "function(){
        v <- reactiveVal()
        observe(v(1))
        observe(v(2))
        observeEvent(v(), shiny::isolate(if(v()) act()))
        function(isolate) isolate(v())
    }",
    )
    .unwrap();
    assert_eq!(rows[0].observations[0].kind, "reactive trigger");
    assert_eq!(rows[3].observations[0].kind, "isolated reactive read");
    assert_eq!(rows[3].score, 1);
    assert_eq!(rows[4].observations[0].kind, "reactive read");
    assert_eq!(lines(&rows[0].shared_state[0].writers), [3, 4]);
}
