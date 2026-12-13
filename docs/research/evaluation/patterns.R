# Parse-only probes. Some expressions refer to names in an enclosing scope.
# Compare the shape of the decisions, not runtime equivalence of the examples.

nested <- function() if (a) if (b) if (c) if (d) if (e) if (f) 1

guards <- function() {
  if (!a) return(NULL)
  if (!b) return(NULL)
  if (!c) return(NULL)
  if (!d) return(NULL)
  if (!e) return(NULL)
  if (!f) return(NULL)
  1
}

loop_body <- function(xs) {
  for (x in xs) {
    if (x > 0) if (b) if (c) if (d) if (e) if (f) print(x)
  }
}

flat_dispatch <- function(x) switch(x, a = 1, b = 2, c = 3, d = 4, e = 5, f = 6)
flat_ladder <- function(x) {
  if (x == "a") 1 else if (x == "b") 2 else if (x == "c") 3 else
    if (x == "d") 4 else if (x == "e") 5 else 6
}

# Vectorised choices and data pipelines
base_ifelse <- function(x) {
  ifelse(x < 1, 0,
    ifelse(x < 2, 1,
      ifelse(x < 3, 2,
        ifelse(x < 4, 3,
          ifelse(x < 5, 4,
            ifelse(x < 6, 5, 6))))))
}
dplyr_if_else <- function(x) {
  dplyr::if_else(x < 1, 0,
    dplyr::if_else(x < 2, 1,
      dplyr::if_else(x < 3, 2,
        dplyr::if_else(x < 4, 3,
          dplyr::if_else(x < 5, 4,
            dplyr::if_else(x < 6, 5, 6))))))
}
dt_fifelse <- function(x) {
  data.table::fifelse(x < 1, 0,
    data.table::fifelse(x < 2, 1,
      data.table::fifelse(x < 3, 2,
        data.table::fifelse(x < 4, 3,
          data.table::fifelse(x < 5, 4,
            data.table::fifelse(x < 6, 5, 6))))))
}
flat_case_when <- function(x) {
  dplyr::case_when(
    x < 1 ~ 0, x < 2 ~ 1, x < 3 ~ 2, x < 4 ~ 3, x < 5 ~ 4, x < 6 ~ 5,
    .default = 6
  )
}
overlap_case_when <- function(x, y, z) {
  dplyr::case_when(
    x & (y | z) ~ 1, (x | y) & !z ~ 2, !x & (y | !z) ~ 3,
    !is.na(x) & (x | z) ~ 4, y & !is.na(z) ~ 5, .default = 6
  )
}
scalar_mixed <- function() a && b || c && d || e && f
vector_mixed <- function() a & b | c & d | e & f
filter_mixed <- function(df) {
  df |> dplyr::filter((a & b | c) & (d | e & f)) |> dplyr::select(a, b)
}
lookup <- function(x) c("a", "b", "c", "d", "e", "f")[x]
direct_condition <- function(x) ifelse(x, ifelse(y, 1, 2), 3)
piped_condition <- function(x) x |> ifelse(ifelse(y, 1, 2), 3)
magrittr_condition <- function(x) x %>% ifelse(ifelse(y, 1, 2), 3)
inside_mutate <- function(df) {
  df |> dplyr::mutate(y = dplyr::if_else(x < 1, 0,
    dplyr::if_else(x < 2, 1,
      dplyr::if_else(x < 3, 2,
        dplyr::if_else(x < 4, 3,
          dplyr::if_else(x < 5, 4,
            dplyr::if_else(x < 6, 5, 6)))))))
}

# Callback syntax and scope
closure_map <- function(xs) {
  if (ok) purrr::map(xs, function(x) if (a) if (b) if (c) 1)
}
shorthand_map <- function(xs) {
  if (ok) purrr::map(xs, \(x) if (a) if (b) if (c) 1)
}
formula_map <- function(xs) {
  if (ok) purrr::map(xs, ~ if (a) if (b) if (c) 1)
}
nested_maps <- function(xs) {
  lapply(xs, function(x) {
    if (a) if (b) if (c) lapply(x, function(y) if (a) if (b) if (c) 1)
  })
}
per_item <- function(xs) lapply(xs, function(x) if (a) if (b) if (c) if (d) if (e) if (f) 1)
handler_expression <- function() {
  tryCatch(if (a) if (b) if (c) 1, error = function(e) if (a) if (b) if (c) 1)
}
handler_reference <- function() {
  tryCatch(if (a) if (b) if (c) 1, error = recover, warning = warn, finally = close(con))
}
r6_methods <- function() {
  R6::R6Class("A", public = list(
    read = function() if (a) if (b) if (c) 1,
    write = function() if (a) if (b) if (c) 1
  ))
}
default_value <- function(x = if (a) 1 else 2) x
direct_recursive <- function(n) if (n < 2) n else direct_recursive(n - 1) + direct_recursive(n - 2)

# Deferred expressions, Shiny and explicit callback boundaries
one_observer <- function(input) {
  shiny::observeEvent(input$go, { if (a) if (b) if (c) if (d) if (e) if (f) 1 })
}
three_observers <- function(input) {
  shiny::observeEvent(input$go, { if (a) if (b) if (c) 1 })
  shiny::observeEvent(input$reset, { if (a) if (b) if (c) 1 })
  shiny::observeEvent(input$save, { if (a) if (b) if (c) 1 })
}
three_closures <- function() {
  register(function() if (a) if (b) if (c) 1)
  register(function() if (a) if (b) if (c) 1)
  register(function() if (a) if (b) if (c) 1)
}
module <- function(id) {
  shiny::moduleServer(id, function(input, output, session) {
    output$x <- shiny::renderText({ if (a) if (b) if (c) if (d) if (e) if (f) 1 })
  })
}
reactive_guards <- function(input) {
  shiny::reactive({
    shiny::req(input$a, input$b, input$c)
    shiny::validate(shiny::need(input$d > 0, "positive"))
    input$d
  })
}
quoted_data <- function() quote(if (a) if (b) if (c) if (d) if (e) if (f) 1)
quoted_then_run <- function() eval(quote(if (a) if (b) if (c) if (d) if (e) if (f) 1))
tidy_capture <- function() rlang::expr(if (a) if (b) if (c) if (d) if (e) if (f) 1)
shadowed_formal <- function(ifelse, x) ifelse(x, 1, 2)
shadowed_local <- function(x) {
  ifelse <- custom
  ifelse(x, 1, 2)
}


# Same input and return value, different syntax for the outer test.
direct_boundary <- function(x, y, z, active, ready, valid) {
  if (active && ready) {
    if (valid) ifelse(x, ifelse(y, ifelse(z, 1, 0), 0), 0)
  }
}
piped_boundary <- function(x, y, z, active, ready, valid) {
  if (active && ready) {
    if (valid) x |> ifelse(ifelse(y, ifelse(z, 1, 0), 0), 0)
  }
}
