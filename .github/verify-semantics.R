# Independent checks on small examples only. No project source is evaluated.
cat(R.version.string, "\n")
for (package in c("knitr", "shiny", "purrr", "data.table", "R6", "rlang", "dplyr")) {
  cat(package, as.character(packageVersion(package)), "\n")
}
binary <- commandArgs(trailingOnly = TRUE)[1]
stopifnot(file.exists(binary))
check <- function(src, status) {
  path <- tempfile(fileext = ".R")
  on.exit(unlink(path))
  writeLines(src, path)
  output <- suppressWarnings(system2(binary, c("check", shQuote(path), "--format=json",
                                               "--explain", "--fail"), stdout = TRUE))
  code <- attr(output, "status")
  stopifnot(identical(if (is.null(code)) 0L else code, status))
  jsonlite::fromJSON(paste(output, collapse = "\n"), simplifyVector = FALSE)
}
for (src in c("x |> sqrt", "f <- function(x, x) x", "x |> f(_)", "x <- _", "x <- '\\q'")) {
  err <- tryCatch({parse(text=src); NULL}, error=conditionMessage)
  stopifnot(is.character(err))
  stopifnot(length(check(src, 2L)$errors) == 1L)
}
for (src in c("x |> f(a=_)", "x |> _[[1]]$key", "x |> f(y |> g(b=_))")) {
  stopifnot(length(parse(text = src)) == 1L, check(src, 0L)$files_scored == 1L)
}
for (callee in c("ifelse", "(base::ifelse)")) {
  f <- paste0("function(x) ", strrep("if(x) ", 5), callee, "(x,1,2)")
  region <- check(f, 1L)$files[[1]]$regions[[1]]
  stopifnot(region$score == 21L, region$unit == "function", region$max_depth == 6L)
}
ticks <- strrep(intToUtf8(96), 3)
open <- paste0(ticks, "{r}")
render <- function(lines) knitr::knit(text=lines, quiet=TRUE, envir=new.env())
html <- render(c("<details>", "<summary>Code</summary>", open, "if(TRUE) 1", ticks, "</details>"))
caption <- render(c(open, "#| fig-cap: |", "#|   eval: false", "if(TRUE) 1", ticks))
disabled <- render(c(open, "#| eval = FALSE", "if(TRUE) 1", ticks))
stopifnot(grepl("[1] 1", html, fixed=TRUE), grepl("[1] 1", caption, fixed=TRUE),
          !grepl("[1] 1", disabled, fixed=TRUE))
A <- R6::R6Class("A", list(run=function(x) if(x) 1 else 2))
B <- R6::R6Class("B", public=list(run=function(x) if(x) 1 else 2))
'j' <- function(x) if(x>0) j(x-1) else "done"
stopifnot(identical(j(3), "done"))
for (x in c(TRUE,FALSE)) {
  built <- FALSE
  result <- rlang::eval_tidy(rlang::expr(if (x) !!({built <- TRUE; if (x) 1 else 2}) else 3))
  stopifnot(built, identical(result, if (x) 1 else 3))
  a <- shiny::reactive(quote(if(x) 1 else 2), quoted=TRUE)
  b <- shiny::reactive(if(x) 1 else 2)
  stopifnot(
    identical(shiny::isolate(a()), shiny::isolate(b())),
    identical(A$new()$run(x), B$new()$run(x)),
    identical(base::ifelse(x,1,2), (base::ifelse)(x,1,2)),
    identical(data.table::fcase(a=x,b=ifelse(x,1,0)),data.table::fcase(x,ifelse(x,1,0))),
    identical(eval(ex=quote(if(x) 1)),eval(expr=quote(if(x) 1))),
    identical(tryCatch(ex=if(x) 1,error=identity),tryCatch(expr=if(x) 1,error=identity)),
    identical((function(x) { {quote <- identity}; quote(if (x) 1 else 2) })(x),if(x) 1 else 2)
  )
}
xs <- list(TRUE, FALSE)
server <- function(input, output, session) {
  a <- shiny::reactiveVal(0)
  b <- shiny::reactiveVal(0)
  shiny::observeEvent(input$go, a(a() + input$step))
  shiny::observe(b(b() + input$step)) |> shiny::bindEvent(input$go)
}
shiny::testServer(server, {
  session$setInputs(step = 3, go = 1)
  session$setInputs(step = 4)
  stopifnot(a() == 3, b() == 3)
  session$setInputs(go = 2)
  stopifnot(a() == 7, b() == 7)
})
stopifnot(
  identical(purrr::modify2(xs, xs, ~ if (.x) .y else FALSE),
            purrr::modify2(xs, xs, function(x, y) if (x) y else FALSE)),
  identical(purrr::head_while(xs, ~ if (.x) TRUE else FALSE),
            purrr::head_while(xs, function(x) if (x) TRUE else FALSE)),
  identical(purrr::map_depth(xs,1,~ if(.x) 1),purrr::map_depth(xs,1,function(y) if(y) 1)),
  !identical(rlang::exprs(1,.named=if(TRUE) TRUE else FALSE),
             rlang::exprs(1,.named=if(FALSE) TRUE else FALSE))
)
value <- c(5, 15, 25, NA)
one <- dplyr::case_when(value > 10 ~ "large", value > 20 ~ "huge", .default="other")
two <- dplyr::case_when(value > 20 ~ "huge", value > 10 ~ "large", .default="other")
stopifnot(one[3] == "large", two[3] == "huge")
df <- data.frame(id = 1:2, flag = c(TRUE, FALSE))
ranked <- data.frame(team = c(1, 1, 2, 2), ok = c(TRUE, FALSE, TRUE, TRUE)) |>
  dplyr::group_by(team) |>
  dplyr::filter(ok) |>
  dplyr::mutate(i = dplyr::row_number())
stopifnot(identical(ranked$i, c(1L, 1L, 2L)), !dplyr::is_grouped_df(dplyr::group_by(ranked)))
orders <- data.frame(id = 1:2, amount = c(5, 7))
tags <- data.frame(id = c(1L, 1L, 2L), tag = c("a", "b", "a"))
total <- function(x) dplyr::summarise(x, total = sum(amount))$total
stopifnot(
  total(orders) == 12,
  total(dplyr::left_join(orders, tags, by = "id")) == 17,
  total(dplyr::left_join(orders, tags, by = "id", multiple = "first")) == 12
)
stopifnot(
  identical(purrr::detect_index(xs, ~ if (.x) TRUE else FALSE),
            purrr::detect_index(xs, function(x) if (x) TRUE else FALSE)),
  identical(dplyr::select(df, tidyselect::where(~ if (is.numeric(.x)) TRUE else FALSE)),
            dplyr::select(df, tidyselect::where(function(x) if (is.numeric(x)) TRUE else FALSE))),
  identical(dplyr::rename_with(df, ~ if (length(.x)) toupper(.x) else .x),
            dplyr::rename_with(df, function(x) if (length(x)) toupper(x) else x))
)
stopifnot(
  identical(bquote(if (x) if (y) 1 else 2), quote(if (x) if (y) 1 else 2)),
  identical(bquote(if (x) .(if (TRUE) 1 else 2)), quote(if (x) 1)),
  identical(bquote(f(..(if (TRUE) list(1, 2))), splice = TRUE), quote(f(1, 2)))
)
logical_values <- c(TRUE, FALSE, NA)
masks <- expand.grid(a = logical_values, b = logical_values, c = logical_values)
stopifnot(
  identical(dplyr::filter(masks, a, b | c),
            dplyr::filter(masks, a, dplyr::if_any(c(b, c)))),
  identical(dplyr::filter(masks, (a & b) | c),
            dplyr::filter(masks, dplyr::if_all(c(a, b)) | c)),
  with(masks, identical(
    ifelse(a, ifelse(b, 1, 0), 0),
    ifelse(a, dplyr::case_when(b ~ 1, !b ~ 0, .default = NA_real_), 0)
  ))
)
left <- data.table::data.table(a = c(-1, 1, 1), b = 1:3, g = c("a", "a", "b"))
right <- data.table::copy(left)
left[a > 0, b := 2, by = g]
right[a > 0, `:=`(b = 2), by = g]
stopifnot(identical(left, right))
left[, total := sum(b), by = g][, share := b / total, by = g]
right[, total := sum(b), by = g]
right[, share := b / total, by = g]
stopifnot(identical(left, right))
cat("R checks passed.\n")
