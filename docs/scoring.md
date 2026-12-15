# How knalr scores R code

Suppose you ask a coding agent to reject negative prices. It adds one
`if` to a function that already checks for empty input and missing values.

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

Why does that one line add **3 points**? By the time you get to it, you
have to remember what the first two checks ruled out.

Save this as `price.R` and run `knalr check price.R --explain`.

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

An `if` costs 1 plus one point for each surrounding check or loop.
That gives **1 + 2 + 3 = 6**. The last line refers back to the `if` on line 4,
column 5.

Try removing missing prices first. That leaves just one check for an
empty vector, even if every price was missing.

```r
mean_price <- function(prices) {
  prices <- prices[!is.na(prices)]
  if (length(prices) == 0) return(NA_real_)
  if (any(prices < 0)) stop("Negative price")
  mean(prices)
}
```

Both checks now cost 1. Try `mean_price(c(NA, 10, 20))` and you should
get 15. An empty vector still gives `NA`, and a negative price still
raises an error.

| Version | knalr | jarl |
| --- | ---: | ---: |
| Nested checks | 6 | 5 |
| Early returns | 2 | 4 |

[jarl's cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
counts paths through a function. Early returns can add paths even when
they make the code easier to read. knalr gives more weight to nesting
and adds nothing for `return()` itself. A dash in the tables means
jarl didn't report a score.

By default, knalr reports scores **above 15**. A score of 15 passes.
The report shows up to three decisions. Use `--explain` to see every
point, even below the limit. Line count and depth don't trigger a
warning.

| If you're working on… | Jump to |
| --- | --- |
| Functions | [Loops](#loops), [alternatives](#choosing-between-alternatives), [conditions](#combining-conditions), [recursion](#recursion) |
| Data analysis | [Filters](#filtering-rows), [vectorised choices](#vectorised-choices), [callbacks](#callbacks), [models and plots](#models-and-plots) |
| Apps and packages | [Shiny](#displaying-a-sales-total-in-shiny), [errors](#errors-and-warnings), [tests](#tests), [methods and quoted code](#other-r-examples) |
| Reports and reviews | [R Markdown and Quarto](#r-markdown-and-quarto), [agent edits](#reviewing-an-agents-changes) |

<details>
<summary>Which versions do these examples use?</summary>

The examples use the [development version](setup.md#development-version)
on `main`. The [0.4.0 release](https://github.com/lukakoning/knalr/blob/v0.4.0/docs/scoring.md)
ships with the installers and GitHub Action. The sections below point
out the additions on `main`.

The jarl scores come from running jarl 0.7.1 on the same code, with
[only its complexity rule enabled](research/jarl.toml) and the lowest
limit it accepts, 1. Compare how each score changes after an edit.
The two tools use different scales.

knalr takes inspiration from [complexipy](https://github.com/rohaquinlop/complexipy)
and [cognitive complexity](https://www.sonarsource.com/resources/cognitive-complexity/).

</details>

## Loops

How many deliveries arrived late? A positive number means days late.
A missing delivery date shouldn't count.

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

<details>
<summary>Show the report for the loop</summary>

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

</details>

The loop costs 1, just like an `if`. The two checks inside it cost 2 and
3. Since the loop only counts, `sum()` can do the same job by counting
the `TRUE` values.

```r
count_late <- function(days) {
  sum(days > 0, na.rm = TRUE)
}
```

| Version | knalr | jarl |
| --- | ---: | ---: |
| Loop with two checks | 6 | 7 |
| `sum(days > 0, na.rm = TRUE)` | 0 | – |

<details>
<summary>How do <code>while</code> and <code>repeat</code> score?</summary>

If each page tells you which URL to fetch next, a loop makes sense.
This `while` costs **1** in knalr and **3** in jarl.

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

Reading batches with `repeat` moves the stopping condition into the
loop. knalr scores 1 for `repeat` and 2 for `if`. jarl scores **4**.

```r
read_batches <- function(con) {
  repeat {
    lines <- readLines(con, n = 1000)
    if (!length(lines)) break
    save_batch(lines)
  }
}
```

</details>

Neither `break` nor `next` adds points in knalr. In the
[monthly sales example](../README.md#example), `next` lets the function
skip a bad file before getting to the store filter. The knalr score
drops from 16 to 9, while jarl scores both versions 10.

## Choosing between alternatives

A shop charges less for shipping on orders of €50 or more. Pickup is free.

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

Both tools score this **3**. In knalr that's one point each for `if`,
`else if` and the final `else`. Writing `else { if (...) ... }` puts the
second check one level deeper. Use `else if` when the options belong
together.

For a choice based on one value, `switch()` is often easier to scan.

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

knalr scores **1** for the choice. jarl scores **4**, counting each
alternative including the fallback. A check inside one of the alternatives would cost 2
in knalr. A check in the expression that selects the file type would cost 1.

## Combining conditions

An owner or an admin can edit a document if the account is active and
the document is unlocked. Assume each input is a single `TRUE` or `FALSE`.

```r
can_edit <- function(owner, admin, active, locked) {
  if (active && owner && !locked) return(TRUE)
  if (active && admin && !locked) return(TRUE)
  FALSE
}
```

<details>
<summary>Show the report for both permission checks</summary>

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

</details>

Each line costs 2. One point comes from `if` and one from the whole
sequence of `&&` operators. Both lines check `active` and `!locked`.
Writing that requirement once makes it easier to see who can edit.

```r
can_edit <- function(owner, admin, active, locked) {
  active && !locked && (owner || admin)
}
```

| Version | knalr | jarl |
| --- | ---: | ---: |
| Two separate checks | 4 | 9 |
| Shared check | 2 | 4 |

knalr counts one sequence of `&&` and one of `||`. Parentheses don't
start a new sequence. jarl counts each operator. If your inputs can be
`NA`, decide what that means for permission before making this edit.

### Filtering rows

Keep paid orders that have shipped or been collected.

```r
paid_orders <- function(orders) {
  orders |> dplyr::filter(paid, shipped | collected)
}
```

In `filter()`, the comma after `paid` means “and”. knalr marks it as
`implicit &`. The `|` means “or”, so the filter scores **2**. jarl
doesn't report a score for this function.

| Condition | knalr |
| --- | ---: |
| `paid & shipped & insured` | 0 |
| `shipped \| collected` | 0 |
| `paid & (shipped \| collected)` | 2 |
| `(paid & shipped) \| (prepaid & collected)` | 3 |

With vectors, knalr only counts sequences when you mix `&` and `|`.
If you need to read the last row twice, names like `paid_shipments`
and `prepaid_pickups` can help.

In data.table the same filter scores **2**. Counting orders by store
adds nothing. jarl doesn't report a score here either.

```r
by_store <- function(orders) {
  orders[paid & (shipped | collected), .N, by = store]
}
```

<details>
<summary>Other ways to write a filter</summary>

In dplyr 1.2 or newer, these versions of the condition all score 2.

```r
dplyr::filter(orders, paid, shipped | collected)
dplyr::filter(orders, paid, dplyr::when_any(shipped, collected))
dplyr::filter(orders, dplyr::when_all(paid, dplyr::when_any(shipped, collected)))
```

`filter_out()` also combines conditions with “and”. The data argument
and options like `.by` stay separate. Run all three lines together
and the report shows a total of 6 for `<script>`.

In data.table, joins, `by`, `:=` and `.SD` add no points by themselves.

</details>

## Vectorised choices

For a delivery report, each missing date means “Pending”. Otherwise
the sign of `days` tells you whether a delivery ran late.

```r
delivery_status <- function(days) {
  dplyr::if_else(
    is.na(days), "Pending",
    dplyr::if_else(days > 0, "Late", "On time")
  )
}
```

The first `if_else()` costs 1. The second sits inside the first one's
“no” branch, so it costs 2. With `case_when()` you can read the
labels in order.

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

Check `delivery_status(c(NA, -1, 0, 2))` after the edit. The missing
value needs its own row or the default would call it “On time”.

Try an empty vector too. Both versions above return `character(0)` for
`numeric(0)`. Base R's `ifelse(logical(0), "Late", "On time")` returns
`logical(0)`. The score won't tell you that the type changed.

### A decision inside a case

A member gets a 10% discount, or 15% for orders of 100 or more.

```r
discount <- dplyr::case_when(
  member ~ dplyr::case_when(total >= 100 ~ 0.15, .default = 0.10),
  .default = 0
)
```

The outer `case_when()` costs zero. The inner one costs **2** for
the second decision about members. Put the more specific
case first and the score drops to **0**.

```r
discount <- dplyr::case_when(
  member & total >= 100 ~ 0.15,
  member ~ 0.10,
  .default = 0
)
```

That order matters. If `member` came first, members would never get 15%.
Both orders score zero.

<details>
<summary>How do data.table, pipes and missing values affect the score?</summary>

In data.table the nested choice still costs 3. These examples assume
you've loaded data.table and `orders` is a data.table.

```r
orders[, status := data.table::fifelse(
  is.na(days), "Pending", data.table::fifelse(days > 0, "Late", "On time")
)]
```

Both updates below score zero. `fcase()` pairs each condition with
a result and `replace_when()` changes just the matching values.

```r
orders[, fee := fcase(pickup, 0, total >= 50, 2.50, default = 4.95)]
orders[, fee := dplyr::replace_when(fee, cancelled ~ 0)]
```

In a case table, the condition keeps the current depth. A decision
in the result or default sits one level deeper. Here the `if_else()`
costs 2.

```r
net_sales <- function(paid, refunded, amount) {
  dplyr::case_when(
    paid ~ dplyr::if_else(refunded, 0, amount),
    .default = 0
  )
}
```

For `ifelse()`, `if_else()` and `fifelse()`, the test stays at the
current depth. The alternatives include `missing` in `if_else()` and
`na` in `fifelse()`. Options like `ptype` and `size` stay at the
current depth.

```r
flag_late <- function(days) {
  (days > 0) |> ifelse("Late", "On time")
}
```

This costs 1, just like `ifelse(days > 0, "Late", "On time")`. A
pipe adds nothing. knalr recognises direct `|>` and `%>%` inputs,
including a direct `_` or `.` placeholder. It matches named arguments
first. More elaborate uses of the magrittr placeholder can be ambiguous.

</details>

## Callbacks

A callback is a function you pass to another function. Here `lapply()`
calls it once per file.

```r
read_files <- function(paths) {
  lapply(paths, \(path) {
    if (!file.exists(path)) return(NULL)
    read.csv(path)
  })
}
```

knalr gives `read_files()` **0** and the callback **1**. The report
points to the check inside the callback. Writing `function(path)` in
place of `\(path)` makes no difference.

The same job in purrr can use a formula.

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

jarl counts the check in the formula towards `read_files()`. knalr
gives it the same score either way.

In dplyr, one callback can handle a whole set of columns.

```r
summarise_scores <- function(df) {
  df |> dplyr::summarise(
    dplyr::across(starts_with("score_"),
      ~ if (all(is.na(.x))) NA_real_ else mean(.x, na.rm = TRUE)
    )
  )
}
```

The callback scores **2** for `if` and `else`, regardless of how many
columns match. knalr gives `summarise_scores()` zero. jarl gives it 2.
Keep the check if an all-missing column should return `NA` instead of
the `NaN` you'd get from `mean()`.

<details>
<summary>Which formula callbacks does knalr recognise?</summary>

- In dplyr, `across()`, `if_any()` and `if_all()` accept a function or a
  direct `list()` of functions in `.fns`. On `main`, [`group_map()`,
  `group_modify()` and `group_walk()`](https://dplyr.tidyverse.org/reference/group_map.html)
  also get separate callback scores.
- In purrr, this covers map and walk functions, `map_if()`, `map_at()`,
  `modify()`, `modify_if()`, `modify_at()`, `reduce()`, `accumulate()`,
  `keep()`, `discard()`, `detect()`, `some()` and `every()`. On `main`,
  it also covers `safely()`, `possibly()`, `quietly()`, `as_mapper()` and
  [`rlang::as_function()`](https://rlang.r-lib.org/reference/as_function.html).

knalr checks the argument where the function belongs. A column selector
or a model formula stays in the surrounding code.

</details>

## Displaying a sales total in Shiny

A checkbox determines whether to include tax. Suppose `filtered_sales()`
returns the sales for the selected stores.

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

Only the column changes. Handle an empty selection first, then format
the total once.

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

jarl counts the checks in `server()`, including the extra return.
knalr names the output that changed. In a server with dozens of
outputs, that tells you where to look.

<details>
<summary>What about reactive expressions, observers and widgets?</summary>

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

knalr scores `server()` 0 and gives `reactive()` and `observeEvent()`
1 each. jarl scores `server()` 5. A condition in the event that triggers Save
would still count towards `server()`.

The same principle applies to `observe()`, `eventReactive()` and Shiny's
`renderPlot()`, `renderCachedPlot()`, `renderUI()`, `renderText()`,
`renderPrint()`, `renderImage()`, `renderTable()` and `renderDataTable()`.
knalr also recognises DT's `renderDT()` and `renderDataTable()`,
`plotly::renderPlotly()` and `leaflet::renderLeaflet()`.

On `main`, the report keeps the output name through a pipe to
[`bindCache()` or `bindEvent()`](https://shiny.posit.co/r/reference/shiny/latest/bindevent.html).
The score can't tell you how several observers interact.

</details>

## Errors and warnings

An optional cache can go missing. If the file exists but can't be read,
`strict = TRUE` lets the caller see the original error.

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
the error handler. The handler function starts at zero and scores **1**
for the `strict` check. jarl scores the two functions **3** and **2**.

Each named handler adds 1 plus its nesting depth. Cleanup in
`finally` adds nothing on its own.

<details>
<summary>Recovering from an error and logging a warning</summary>

```r
parse_date <- function(x) {
  rlang::try_fetch(as.Date(x), error = function(e) as.Date(NA))
}
```

The error handler in `try_fetch()` supplies a fallback. In
`withCallingHandlers()`, a handler can log a warning and let the
calculation continue.

```r
fit_model <- function(data, log_path) {
  withCallingHandlers(
    lm(price ~ area, data = data),
    warning = function(w) write(conditionMessage(w), log_path, append = TRUE)
  )
}
```

Each outer function scores 1 in knalr and each handler function scores
zero. jarl reports no scores here. The label `calling handler` helps
distinguish the warning log from a recovery step.

</details>

## Recursion

To find a product's top-level category, follow the parent IDs until
one has no parent. Assume `parents` is a named vector with `NA` at each root.

```r
root_category <- function(id, parents) {
  parent <- parents[[id]]
  if (is.na(parent)) return(id)
  root_category(parent, parents)
}
```

knalr scores **2**, one for the stopping condition and one for the
call back to `root_category()`. jarl scores **3**. Even if a function
calls itself in several places, knalr adds the recursion point only
once. It doesn't trace a cycle through other functions.

## Tests

A file can contain dozens of short tests. knalr scores each
`test_that()` block separately so the report can name the test that
needs attention.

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
doesn't report a function score for either block. A loop outside the
tests counts towards `<script>`, the score for code outside functions.

On `main`, the same rule applies to `describe()` and `it()` when
there's a literal description or a braced body.

```r
describe("import", {
  it("accepts each supported format", {
    for (path in examples) expect_s3_class(read_table(path), "data.frame")
  })
})
```

The outer group scores 0 and the test scores 1. Git uses a literal
description to identify the test after edits. Code that builds the
description still counts in the surrounding group.

## Models and plots

In a model, `~` describes the relationship you're fitting. On `main`,
only the survey subset adds points in these examples.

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

### ggplot2

With ggplot2 loaded and sales in date order, label the last observation
on a line chart and display zero as “Free”.

```r
ggplot(sales, aes(month, amount)) +
  geom_line() +
  geom_text(data = ~ tail(.x, 1), aes(label = amount)) +
  scale_y_continuous(labels = ~ ifelse(.x == 0, "Free", paste0("$", .x)))
```

On `main`, knalr gives the `data` callback **0** and the `labels`
callback **1** for `ifelse()`. Adding a layer or mapping a variable in
`aes()` costs nothing. jarl reports no function scores here.

knalr recognises named `data` callbacks in [`geom_*()` and `stat_*()`](https://ggplot2.tidyverse.org/reference/geom_point.html)
and `ggplot2::layer()`, and for named `labels`, `breaks`, `minor_breaks`
and `limits` in [`scale_*()`](https://ggplot2.tidyverse.org/reference/scale_continuous.html).

## R Markdown and Quarto

The [development version](setup.md#development-version) checks each
R chunk separately. Save this as `survey.qmd`.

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

`knalr check survey.qmd --explain` points to the original document lines.

```text
survey.qmd:4:1  <chunk estimate>
  Cognitive complexity 3  (6 lines, depth 2)
  5 | if (nrow(responses) > 0) {
    | ^^ +1  if
  6 |   if (weighted) {
    |   ^^ +2  if inside if at 5:1
```

In `.Rmd` you can put the label in the chunk header, `{r estimate}`. A function inside a chunk gets its own score.
Adding another chunk leaves this one at 3.

knalr skips chunks with `eval=FALSE` or `#| eval: false`. Hidden setup
chunks still count. It reads simple labels and options in
[knitr headers](https://yihui.org/knitr/options/) and
[Quarto cells](https://quarto.org/docs/computations/execution-options.html).
It skips inline R and other languages and never renders the document.
An invalid R chunk or missing closing fence makes the check incomplete.

## Other R examples

<details>
<summary>Default arguments and functions inside functions</summary>

```r
format_price <- function(x, digits = if (is.integer(x)) 0 else 2) {
  formatC(x, format = "f", digits = digits)
}
```

The default for `digits` belongs to `format_price()`. The `if` and
`else` give it 2 points. jarl reports no score. If a default is itself
a function, it starts a separate score, just like a function defined
inside a loop.

</details>

<details>
<summary>S3, S4, S7 and R6 methods</summary>

Suppose an invoice should show “Paid” above the total. These S3, S4
and S7 methods each score **1** in knalr and **2** in jarl.

```r
print.invoice <- function(x, ...) {
  if (x$paid) cat("Paid\n")
  cat("Total", x$total, "\n")
  invisible(x)
}
```

```r
setMethod("show", "Invoice", function(object) {
  if (object@paid) cat("Paid\n")
  cat("Total", object@total, "\n")
})
```

```r
S7::method(print, Invoice) <- function(x, ...) {
  if (x@paid) cat("Paid\n")
  cat("Total", x@total, "\n")
  invisible(x)
}
```

The report uses the S3 name, the S4 signature or the S7 assignment
to identify the method. knalr also recognises `registerS3method()`.
S7 validators and constructors get separate scores when you write them
as functions. The [runnable class examples](../tests/fixtures/methods.R)
include a method that takes two classes.

In R6, the check belongs to `add()`. The method scores 1 in knalr
and 2 in jarl.

```r
Cart <- R6::R6Class("Cart", public = list(
  items = numeric(),
  add = function(price) {
    if (price < 0) stop("Negative price")
    self$items <- c(self$items, price)
  }
))
```

</details>

<details>
<summary>Quoted R code and rlang</summary>

```r
rule <- quote(if (include_tax) gross else net)
amount <- eval(quote(if (include_tax) gross else net))
```

Storing the expression costs zero. The second line evaluates it
directly, so the `if` and `else` contribute 2 to `<script>`.

```r
rule <- rlang::expr(if (include_tax) gross else net)
amount <- rlang::eval_tidy(rlang::expr(if (include_tax) gross else net))
```

The same distinction applies to rlang. With `!!`, the choice of column
happens while you build the expression.

```r
make_total <- function(include_tax) {
  rlang::expr(sum(!!(if (include_tax) rlang::sym("gross") else rlang::sym("net"))))
}
```

Both tools score `make_total()` **2**. knalr counts the decision
inside `!!`, even though the sum will run later.

knalr skips stored code in `quote()`, `expression()`, `alist()`,
`substitute()`, `rlang::expr()`, `quo()`, `exprs()` and `quos()`.
It checks the environment argument of `substitute()` and the code
inside `!!` and `!!!`. It recognises one layer of direct evaluation
with `eval()`, `eval.parent()`, `rlang::eval_bare()` or `rlang::eval_tidy()`.
It can't follow a stored expression through a variable.

</details>

## Reviewing an agent's changes

In the [sales example](setup.md#review-an-agents-edits), adding the
store filter takes `read_sales()` from 12 to 16. With
`knalr check --base HEAD`, the report marks the new check with
`[new]`. It also flags a change from 25 to 26 and leaves an
unchanged score of 25 alone.

You can put this in your agent instructions.

> Run `knalr check --base HEAD`. For each finding, explain which inputs
> reach the flagged line. Simplify the code where you can, keep the same
> behaviour for missing values and errors, and run the relevant tests.

knalr reads the code without running it. It recognises direct calls
like `if_else()` and `dplyr::if_else()`. A function argument with the same
name can hide a bare call. Aliases and functions created at runtime can
escape the check.

See [what knalr flagged in 30 R packages](research/evaluation/README.md)
for examples where leaving the code alone made sense.
