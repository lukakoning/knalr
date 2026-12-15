# How knalr scores R code

knalr calculates a cognitive complexity score for each R function.
The score starts at zero. Decisions and loops add points, and they
cost more when nested. Code outside functions gets a separate score
called `<script>`.

By default, `knalr check` reports scores **above 15**. The report shows
up to three of the decisions that contributed most. With `--explain`,
it shows every point, including scores below the limit.

The examples use the [development version of knalr](setup.md#development-version)
and [jarl 0.7.1's cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity).
The installers and GitHub Action use
[knalr 0.4.0](https://github.com/lukakoning/knalr/blob/v0.4.0/docs/scoring.md).

## Nested conditions and early returns

An `if` costs 1 plus one point for each level of nesting.
In `mean_price()`, the check for negative prices sits inside two
other checks, so that line alone adds 3 points.

```r
mean_price <- function(prices) {
  if (length(prices) > 0) {
    if (!all(is.na(prices))) {
      if (any(prices < 0, na.rm = TRUE)) stop("Negative price")
      return(mean(prices, na.rm = TRUE))
    }
  }
  NA_real_
}
```

The report for `price.R` shows how the points add up.

```text
price.R:1:15  mean_price
  Cognitive complexity 6  (9 lines, depth 3)
  2 | if (length(prices) > 0) {
    | ^^ +1  if
  3 |   if (!all(is.na(prices))) {
    |   ^^ +2  if inside if at 2:3
  4 |     if (any(prices < 0, na.rm = TRUE)) stop("Negative price")
    |     ^^ +3  if inside if at 3:5
```

The total is **1 + 2 + 3 = 6**. On the last line, `4:5` refers to
the enclosing `if` on line 4, column 5.

Removing missing prices first leaves just two checks. An empty vector
and a vector of missing prices now take the same path through the
function.

```r
mean_price <- function(prices) {
  prices <- prices[!is.na(prices)]
  if (length(prices) == 0) return(NA_real_)
  if (any(prices < 0)) stop("Negative price")
  mean(prices)
}
```

Both checks cost 1. The knalr score drops **from 6 to 2**.
jarl's score drops **from 5 to 4**. jarl counts paths through the
function, including early returns. In knalr, `return()` and `stop()`
add no points of their own.

## Loops

A `for`, `while` or `repeat` loop costs 1 plus its nesting depth.
Checks inside the loop sit one level deeper. Neither `break` nor
`next` adds points.

### `for` loops

In `count_late()`, positive values are days late. The loop skips missing
values and counts the remaining values above zero.

```r
count_late <- function(days) {
  n <- 0L
  for (day in days) {
    if (!is.na(day)) {
      if (day > 0) n <- n + 1L
    }
  }
  n
}
```

```text
late.R:1:15  count_late
  Cognitive complexity 6  (9 lines, depth 3)
  3 | for (day in days) {
    | ^^^ +1  for
  4 |   if (!is.na(day)) {
    |   ^^ +2  if inside for at 3:3
  5 |     if (day > 0) n <- n + 1L
    |     ^^ +3  if inside if at 4:5
```

The loop costs 1 and the two checks cost 2 and 3. Since the only
result is a count, `sum()` can count the `TRUE` values directly.

```r
count_late <- function(days) {
  sum(days > 0, na.rm = TRUE)
}
```

knalr scores the loop **6** and the vectorised version **0**.
jarl scores the loop **7** and reports no score for the second version.

In the [monthly sales example](../README.md#example), each iteration
also reads a file. The loop stays, but `next` skips unsuitable files
before the store filter. That brings knalr's score down from 16 to 9.
jarl scores both versions 10.

### `while` and `repeat` loops

A `while` loop includes the stopping condition in the loop itself.
Here each page of results supplies the URL for the next page.

```r
read_pages <- function(url) {
  pages <- list()
  while (!is.null(url)) {
    page <- fetch_page(url)
    pages[[length(pages) + 1L]] <- page$rows
    url <- page$next_url
  }
  dplyr::bind_rows(pages)
}
```

knalr scores `read_pages()` **1** and jarl scores it **3**.

With `repeat`, the stopping condition often needs a separate `if`
inside the loop.

```r
read_batches <- function(con) {
  repeat {
    lines <- readLines(con, n = 1000)
    if (!length(lines)) break
    save_batch(lines)
  }
}
```

The `repeat` costs 1 and the `if` costs 2. That gives `read_batches()`
**3** in knalr and **4** in jarl.

## `else if` and `else`

Each `else if` and the final `else` add one point. All the alternatives
in the chain have the same nesting depth.

```r
shipping_fee <- function(total, pickup) {
  if (pickup) {
    0
  } else if (total >= 50) {
    2.50
  } else {
    4.95
  }
}
```

Both tools score `shipping_fee()` **3**. In knalr, writing
`else { if (...) ... }` would add a separate `else` and put the
second `if` one level deeper.

## `switch()`

knalr counts a `switch()` once, regardless of how many alternatives
it offers. jarl counts each alternative.

```r
read_table <- function(path) {
  switch(tolower(tools::file_ext(path)),
    csv = read.csv(path),
    tsv = read.delim(path),
    rds = readRDS(path),
    stop("Unknown file type")
  )
}
```

Choosing a reader by file extension costs **1** in knalr and **4**
in jarl, including the fallback. An `if` inside one of the alternatives
would cost 2 in knalr. An `if` in the expression that selects the file
type would cost 1.

## Logical operators

### Short-circuit operators `&&` and `||`

knalr adds one point for a sequence of the same operator. Switching
between `&&` and `||` starts a new sequence. Parentheses alone don't.

In `can_edit()`, an owner or admin can edit an unlocked document
if the account is active. Each input is a single `TRUE` or `FALSE`.

```r
can_edit <- function(owner, admin, active, locked) {
  if (active && owner && !locked) return(TRUE)
  if (active && admin && !locked) return(TRUE)
  FALSE
}
```

```text
edit.R:1:13  can_edit
  Cognitive complexity 4  (5 lines, depth 1)
  2 | if (active && owner && !locked) return(TRUE)
    | ^^ +1  if
    |            ^^ +1  &&
  3 | if (active && admin && !locked) return(TRUE)
    | ^^ +1  if
    |            ^^ +1  &&
```

Each line costs 2, one point for `if` and one for the whole sequence
of `&&` operators. Both lines check `active` and `!locked`.

```r
can_edit <- function(owner, admin, active, locked) {
  active && !locked && (owner || admin)
}
```

With the shared conditions in one place, only two sequences remain.
knalr's score drops **from 4 to 2**. jarl counts each operator
separately and its score drops **from 9 to 4**.

The two versions can behave differently with missing inputs. An `if`
condition of `NA` raises an error, whereas a logical expression can
return `NA`.

### Vectorised conditions with `&` and `|`

For vectors, knalr counts sequences only when the expression mixes
`&` and `|`.

| Condition | knalr |
| --- | ---: |
| `paid & shipped & insured` | 0 |
| `shipped \| collected` | 0 |
| `paid & (shipped \| collected)` | 2 |
| `(paid & shipped) \| (prepaid & collected)` | 3 |

The last row combines two groups of orders. Names like
`paid_shipments` and `prepaid_pickups` make the distinction explicit.

### Row filters in dplyr and data.table

In `dplyr::filter()`, a comma between conditions means “and”.
The report marks it as `implicit &`.

```r
paid_orders <- function(orders) {
  orders |> dplyr::filter(paid, shipped | collected)
}
```

The comma after `paid` and the `|` together cost **2**. The equivalent
filter in data.table also scores **2**. jarl reports no score for
either function.

```r
by_store <- function(orders) {
  orders[paid & (shipped | collected), .N, by = store]
}
```

Counting orders by store adds nothing. Joins, `by`, `:=` and `.SD`
have no cost of their own.

### `when_all()`, `when_any()` and `filter_out()`

In dplyr 1.2 or newer, `when_all()` combines conditions with “and”
and `when_any()` combines them with “or”. Each of these filters scores 2.

```r
dplyr::filter(orders, paid, shipped | collected)
dplyr::filter(orders, paid, dplyr::when_any(shipped, collected))
dplyr::filter(orders, dplyr::when_all(paid, dplyr::when_any(shipped, collected)))
```

Together the three calls give `<script>` a score of 6.
`filter_out()` also combines conditions with “and”. The data argument
and options like `.by` stay separate.

## Vectorised choices

### `ifelse()`, `if_else()` and `fifelse()`

Each call costs 1 plus its nesting depth. The condition stays at the
current depth. A decision in one of the results sits one level deeper.

```r
delivery_status <- function(days) {
  dplyr::if_else(
    is.na(days), "Pending",
    dplyr::if_else(days > 0, "Late", "On time")
  )
}
```

The first `if_else()` costs 1. The second costs 2 because it supplies
the result when `days` isn't missing.

### `case_when()`

A flat `case_when()` adds no points. Each row gives a condition and
the corresponding result.

```r
delivery_status <- function(days) {
  dplyr::case_when(
    is.na(days) ~ "Pending",
    days > 0 ~ "Late",
    .default = "On time"
  )
}
```

| Version | knalr | jarl |
| --- | ---: | ---: |
| Nested `dplyr::if_else()` | 3 | – |
| Same calls with `ifelse()` or `data.table::fifelse()` | 3 | – |
| Flat `case_when()` | 0 | – |

A dash means jarl didn't report a score with its
[reporting limit set to 1](research/jarl.toml).

The missing-value row matters. Without it, the default would label
a missing delivery date “On time”. Both dplyr versions return
`character(0)` for empty input. Base R's
`ifelse(logical(0), "Late", "On time")` returns `logical(0)`.

### Nested `case_when()` calls

A second `case_when()` inside a result counts as a nested decision.
Here the discount depends on membership and, for members, the order total.

```r
discount <- dplyr::case_when(
  member ~ dplyr::case_when(total >= 100 ~ 0.15, .default = 0.10),
  .default = 0
)
```

The inner `case_when()` costs **2**. Listing the higher discount
first lets both membership rules sit in one table.

```r
discount <- dplyr::case_when(
  member & total >= 100 ~ 0.15,
  member ~ 0.10,
  .default = 0
)
```

This scores **0**. Reversing the rows would also score zero, even
though the first match would then give every member 10%.

### `fcase()` and `replace_when()`

In a data.table update, the `:=` assignment adds nothing. The nested
`fifelse()` calls still cost 3.

```r
orders[, status := data.table::fifelse(
  is.na(days), "Pending", data.table::fifelse(days > 0, "Late", "On time")
)]
```

A flat `fcase()` pairs each condition with a result.
`replace_when()` changes only the matching values. Both updates
below score zero.

```r
orders[, fee := fcase(pickup, 0, total >= 50, 2.50, default = 4.95)]
orders[, fee := dplyr::replace_when(fee, cancelled ~ 0)]
```

In all three case functions, a decision in a result or the default
sits one level deeper. For example, the `if_else()` below costs 2.

```r
net_sales <- function(paid, refunded, amount) {
  dplyr::case_when(
    paid ~ dplyr::if_else(refunded, 0, amount),
    .default = 0
  )
}
```

### Pipes and named arguments

A pipe adds no points. knalr counts the input once, in the argument
where it belongs.

```r
flag_late <- function(days) {
  (days > 0) |> ifelse("Late", "On time")
}
```

This scores 1, just like `ifelse(days > 0, "Late", "On time")`.
knalr matches named arguments first and recognises direct `_` and `.`
placeholders in `|>` and `%>%` calls.

A decision in the `missing` argument of `if_else()` or the `na`
argument of `fifelse()` counts as a decision in a result. Options
like `ptype` and `size` stay at the surrounding depth.

knalr recognises direct calls such as `if_else()` and `dplyr::if_else()`.
It reads the source without running R, so it can't reliably identify
aliases or functions created at runtime.

## Callbacks

A function passed to another function gets its own score. Here
`lapply()` calls the same function once per file.

```r
read_files <- function(paths) {
  lapply(paths, \(path) {
    if (!file.exists(path)) return(NULL)
    read.csv(path)
  })
}
```

knalr gives `read_files()` **0** and the callback **1**.
Writing `function(path)` in place of `\(path)` makes no difference.

### Formula callbacks in purrr

In `purrr::map()`, a one-sided formula can serve as the callback.

```r
read_files <- function(paths) {
  purrr::map(paths, ~ {
    if (!file.exists(.x)) return(NULL)
    read.csv(.x)
  })
}
```

| Version | knalr outer | knalr callback | jarl outer | jarl callback |
| --- | ---: | ---: | ---: | ---: |
| `lapply()` with a function | 0 | 1 | – | 3 |
| `purrr::map()` with a formula | 0 | 1 | 3 | – |

jarl counts the check in the formula towards `read_files()`.
knalr assigns it to the callback in both versions.

This applies to purrr's map and walk functions, including `map_if()`
and `map_at()`, as well as `modify()`, `modify_if()`, `modify_at()`,
`reduce()`, `accumulate()`, `keep()`, `discard()`, `detect()`, `some()`
and `every()`. The development version also recognises `safely()`,
`possibly()`, `quietly()`, `as_mapper()` and
[`rlang::as_function()`](https://rlang.r-lib.org/reference/as_function.html).

### Formula callbacks in dplyr

In `across()`, the function in `.fns` gets its own score, regardless
of how many columns match.

```r
summarise_scores <- function(df) {
  df |> dplyr::summarise(
    dplyr::across(starts_with("score_"),
      ~ if (all(is.na(.x))) NA_real_ else mean(.x, na.rm = TRUE)
    )
  )
}
```

The callback scores **2** for `if` and `else`. knalr gives
`summarise_scores()` zero and jarl gives it 2. The check makes an
all-missing column return `NA` instead of the `NaN` that
`mean(x, na.rm = TRUE)` would return.

The same rule applies to `if_any()` and `if_all()`, including a direct
`list()` of functions in `.fns`. The development version also scores
callbacks in [`group_map()`, `group_modify()` and `group_walk()`](https://dplyr.tidyverse.org/reference/group_map.html)
separately. Column selectors stay in the surrounding function.

## Shiny

knalr scores each reactive expression, observer and render expression
separately. The report includes the output name when it appears in the
assignment, as in `output$total`.

### Render functions

In this `renderText()` call, the first check handles an empty selection.
The second determines whether the total includes tax.

```r
server <- function(input, output, session) {
  output$total <- renderText({
    x <- filtered_sales()
    if (nrow(x) > 0) {
      if (input$include_tax) {
        sprintf("%.2f", sum(x$gross))
      } else {
        sprintf("%.2f", sum(x$net))
      }
    } else {
      "No sales"
    }
  })
}
```

The two `if` statements cost 1 and 2. Each `else` adds 1, bringing
the output's score to **5**.

An early return handles the empty selection. The remaining condition
selects a column, so the calculation and formatting appear only once.

```r
server <- function(input, output, session) {
  output$total <- renderText({
    x <- filtered_sales()
    if (nrow(x) == 0) return("No sales")

    amount <- if (input$include_tax) x$gross else x$net
    sprintf("%.2f", sum(amount))
  })
}
```

| Version | knalr for `server()` | knalr for `output$total` | jarl for `server()` |
| --- | ---: | ---: | ---: |
| Nested checks | 0 | 5 | 3 |
| Early return | 0 | 3 | 4 |

jarl counts both checks in `server()` and adds a path for the early
return. In knalr, only the score for `output$total` changes.

### Reactive expressions and observers

In `observeEvent()`, the code that runs when the event occurs gets its
own score. A condition in the event expression itself still counts
towards the enclosing function.

```r
server <- function(input, output, session) {
  selected <- reactive({
    if (is.null(input$store)) return(sales)
    subset(sales, store == input$store)
  })
  observeEvent(input$save, {
    if (nrow(selected()) == 0) return()
    save_sales(selected())
  })
}
```

knalr scores `server()` **0**, with **1** each for `reactive()` and
`observeEvent()`. jarl scores `server()` **5**. The individual scores
don't measure how the observers interact.

### Supported Shiny functions and widgets

knalr also recognises `observe()`, `eventReactive()`, `renderPlot()`,
`renderCachedPlot()`, `renderUI()`, `renderPrint()`, `renderImage()`,
`renderTable()` and `renderDataTable()`. Widget support includes
DT's `renderDT()` and `renderDataTable()`, `plotly::renderPlotly()`
and `leaflet::renderLeaflet()`.

On `main`, the report keeps the output name through a pipe to
[`bindCache()` or `bindEvent()`](https://shiny.posit.co/r/reference/shiny/latest/bindevent.html).

## Errors and warnings

### `tryCatch()`

Each named handler adds 1 plus its nesting depth. The handler
function gets its own score. Cleanup in `finally` adds nothing
on its own.

```r
read_cache <- function(path, strict = FALSE) {
  if (!file.exists(path)) return(NULL)
  tryCatch(
    readRDS(path),
    error = function(e) {
      if (strict) stop(e)
      NULL
    }
  )
}
```

knalr gives `read_cache()` **2**, one for the file check and one for
the error handler. The handler function scores **1** for the check
that decides whether to rethrow the error. jarl scores the two
functions **3** and **2**.

### `try_fetch()` and `withCallingHandlers()`

The error handler in `try_fetch()` supplies a fallback when a date
can't be parsed.

```r
parse_date <- function(x) {
  rlang::try_fetch(as.Date(x), error = function(e) as.Date(NA))
}
```

A handler in `withCallingHandlers()` can log a warning and let the
calculation continue.

```r
fit_model <- function(data, log_path) {
  withCallingHandlers(
    lm(price ~ area, data = data),
    warning = function(w) write(conditionMessage(w), log_path, append = TRUE)
  )
}
```

Each outer function scores 1 in knalr and each handler function
scores zero. jarl reports no scores here. The label `calling handler`
distinguishes the warning log from the recovery step.

## Direct recursion

A function that calls itself gets one extra point, even if it makes
that call in several places.

```r
root_category <- function(id, parents) {
  parent <- parents[[id]]
  if (is.na(parent)) return(id)
  root_category(parent, parents)
}
```

Each category has a parent ID in `parents`, with `NA` at the root.
knalr scores **2**, one for the stopping condition and one for the
call back to `root_category()`. jarl scores **3**. knalr doesn't trace
cycles through other functions.

## testthat

### `test_that()`

Each test gets its own score. A loop outside the tests counts towards
`<script>`, the score for code outside functions.

```r
test_that("a missing file uses the default settings", {
  expect_equal(read_settings(tempfile()), default_settings())
})

test_that("each store gets an export", {
  for (store in stores) {
    expect_true(file.exists(file.path(folder, paste0(store, ".csv"))))
  }
})
```

The first test scores **0** and the second **1** for the loop. jarl
doesn't report a function score for either block.

### `describe()` and `it()`

On `main`, the same rule applies to `describe()` and `it()` when
there's a literal description or a braced body.

```r
describe("import", {
  it("accepts each supported format", {
    for (path in examples) expect_s3_class(read_table(path), "data.frame")
  })
})
```

The outer group scores 0 and the test scores 1. Git comparisons use
a literal description to identify the test after edits. Code that
builds the description still counts in the surrounding group.

## Model formulas and survey designs

A model formula describes the relationship between variables.
In these examples, only the survey subset adds points on `main`.

```r
fit <- lme4::lmer(Reaction ~ Days + (Days || Subject), data = sleepstudy)
means <- survey::svyby(~income, ~region, design, survey::svymean)
model <- survey::svyglm(income ~ age * education, design = design,
  subset = eligible & (working | retired)
)
```

- In the mixed model, `(Days || Subject)` specifies
  [uncorrelated random effects](https://lme4.github.io/lme4/reference/lmer.html).
  knalr 0.4.0 counts `||` as a logical operator. The development version
  gives this term zero, like `(1 | Subject) + (0 + Days | Subject)`.
- [`svyby()`](https://rdrr.io/cran/survey/man/svyby.html) uses formulas
  to select income and group by region. Both cost zero.
- The [interaction](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/formula.html)
  `age * education` costs zero. Mixing `&` and `|` in `subset` costs 2.

jarl has no enclosing function to score in this script.

## ggplot2

Adding a layer or mapping a variable in `aes()` costs nothing. On
`main`, a formula that supplies data or formats axis labels gets its
own callback score.

```r
ggplot(sales, aes(month, amount)) +
  geom_line() +
  geom_text(data = ~ tail(.x, 1), aes(label = amount)) +
  scale_y_continuous(labels = ~ ifelse(.x == 0, "Free", paste0("$", .x)))
```

The `data` callback selects the last row and scores **0**. The
`labels` callback scores **1** for the `ifelse()` that displays zero
as “Free”. jarl reports no function scores here.

knalr recognises the named `data` argument in
[`geom_*()` and `stat_*()`](https://ggplot2.tidyverse.org/reference/geom_point.html)
and in `ggplot2::layer()`. For
[`scale_*()`](https://ggplot2.tidyverse.org/reference/scale_continuous.html),
the named callback arguments are `labels`, `breaks`, `minor_breaks`
and `limits`.

## R Markdown and Quarto

The [development version](setup.md#development-version) scores
each R chunk separately. A function inside a chunk still gets its
own score.

````markdown
# Survey results

```{r}
#| label: estimate
if (nrow(responses) > 0) {
  if (weighted) {
    print(survey::svymean(~income, design))
  }
}
```
````

In `survey.qmd`, the chunk named `estimate` scores **3** for the two
nested checks. The report uses the original document's line numbers.

```text
survey.qmd:4:1  <chunk estimate>
  Cognitive complexity 3  (6 lines, depth 2)
  5 | if (nrow(responses) > 0) {
    | ^^ +1  if
  6 |   if (weighted) {
    |   ^^ +2  if inside if at 5:1
```

In an `.Rmd` file, the chunk label can also appear in the header,
as in `{r estimate}`. knalr reads simple labels and options in
[knitr headers](https://yihui.org/knitr/options/) and
[Quarto cells](https://quarto.org/docs/computations/execution-options.html).

Chunks with `eval=FALSE` or `#| eval: false` don't count. Hidden setup
chunks do. knalr skips inline R and other languages and never renders
the document. Invalid R in a checked chunk or a missing closing fence
makes the check incomplete.

## Default arguments and nested functions

A decision in a default argument counts towards the function that
declares it. In `format_price()`, the default number of decimal places
depends on the input type.

```r
format_price <- function(x, digits = if (is.integer(x)) 0 else 2) {
  formatC(x, format = "f", digits = digits)
}
```

The `if` and `else` give `format_price()` **2** points. jarl reports
no score. A function defined inside another function starts at zero,
even if it appears inside a loop or as a default argument.

## S3, S4, S7 and R6 methods

Each method gets a separate score. The report identifies it by the
S3 name, the S4 signature or the S7 assignment.

### S3

```r
print.invoice <- function(x, ...) {
  if (x$paid) cat("Paid\n")
  cat("Total", x$total, "\n")
  invisible(x)
}
```

### S4

```r
setMethod("show", "Invoice", function(object) {
  if (object@paid) cat("Paid\n")
  cat("Total", object@total, "\n")
})
```

### S7

```r
S7::method(print, Invoice) <- function(x, ...) {
  if (x@paid) cat("Paid\n")
  cat("Total", x@total, "\n")
  invisible(x)
}
```

Each of these three methods scores **1** in knalr for the check on
payment status and **2** in jarl. knalr also recognises
`registerS3method()`.
S7 validators and constructors written as functions get their own
scores. The [class examples](../tests/fixtures/methods.R) include
a method that takes two classes.

### R6

```r
Cart <- R6::R6Class("Cart", public = list(
  items = numeric(),
  add = function(price) {
    if (price < 0) stop("Negative price")
    self$items <- c(self$items, price)
  }
))
```

The negative-price check belongs to `add()`. The method scores **1**
in knalr and **2** in jarl.

## Quoted R code and rlang

### Stored and evaluated expressions

Storing a quoted expression costs zero. When `eval()` wraps
`quote()` directly, knalr counts the decisions inside it.

```r
rule <- quote(if (include_tax) gross else net)
amount <- eval(quote(if (include_tax) gross else net))
```

The second line adds 2 to `<script>` for `if` and `else`. The same
distinction applies to `rlang::expr()` and `rlang::eval_tidy()`.

```r
rule <- rlang::expr(if (include_tax) gross else net)
amount <- rlang::eval_tidy(rlang::expr(if (include_tax) gross else net))
```

knalr skips stored code in `quote()`, `expression()`, `alist()`,
`substitute()`, `rlang::expr()`, `quo()`, `exprs()` and `quos()`.
It checks the environment argument of `substitute()` and recognises
one layer of direct evaluation with `eval()`, `eval.parent()`,
`rlang::eval_bare()` or `rlang::eval_tidy()`. It can't follow a stored
expression through a variable.

### Injection with `!!` and `!!!`

knalr counts decisions inside `!!` and `!!!` because those expressions
run while R builds the surrounding expression.

```r
make_total <- function(include_tax) {
  rlang::expr(sum(!!(if (include_tax) rlang::sym("gross") else rlang::sym("net"))))
}
```

The choice between `gross` and `net` happens when `make_total()` builds
the expression. The sum runs later. Both tools score `make_total()` **2**.
