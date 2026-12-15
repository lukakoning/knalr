# Reading a knalr report

Start with `knalr check R` in a package or `knalr check analysis.R` for a script. A score estimates how many decisions
you have to keep in mind to follow one function. A higher score is a reason
to read that function more closely.

For a finding, knalr marks up to three decisions and offers a tip when
the code suggests a particular improvement. The line count
includes comments and blank lines. Depth tells you how many decisions or
loops are nested at the deepest point. Only the score can trigger a finding.
Use `--explain` to see every point in source order, even below the limit.

In the first example, the carets on line 5 mark an `if`. It adds three
points because it sits inside another `if` and a loop. The reference
`at 4:5` points back to the enclosing check at line 4, column 5.

## What to look for

| What you see | Why it matters | What to try |
| --- | --- | --- |
| A costly `if` deep inside other checks | You have to remember every condition above it. | Handle an empty input or invalid value early. |
| A loop with several checks inside | The reader has to follow both the iteration and the branches. | See whether a familiar R function already expresses the calculation. |
| Several `&&` and `\|\|` entries | Switching between “all” and “any” can obscure the rule. | Name the shared condition or express the rule once. |
| Nested `ifelse()`, `if_else()` or `fifelse()` calls | Each fallback opens another choice. | Try indexing a vector or laying out the rules with `case_when()`. Test missing values and types. |
| A `handler` in `tryCatch()` or `try_fetch()` | An error or warning has its own recovery path. | Check for repeated recovery steps. |
| A high score inside a short function | The work may be inside a callback passed to `lapply()` or `purrr::map()`. | Look at the callback's own line and score. |
| `<script>` | Decisions occur outside functions. | Check the script's main steps, especially loops that do several jobs. |

The score starts at zero. An `if`, loop, `switch()`, `ifelse()`, `if_else()`, `fifelse()` or
named condition handler costs one point
plus the number of enclosing control-flow bodies. Each direct `else if` or
final `else` costs one. Calling a function recursively adds one point once. Braces, early returns, ordinary function calls and
pipes add nothing on their own. An anonymous function starts a fresh score.

In `filter(sales, paid, online | collected)`, the comma after `paid`
means “and”. Mixing “and” with “or” costs two points, just like
`paid & (online | collected)`. If the rule takes time to work out,
give it a name. Check what happens when a value is missing.

A flat `case_when()` costs nothing by itself. A second decision inside a
result, as in `case_when(paid ~ if_else(refunded, 0, amount))`, costs two
points. Consider calculating the refund amount separately if it would make
the cases easier to read.

Each Shiny output, reactive expression and `test_that()` block gets its
own score. Look for an output name such as `output$total` or the test
description. A formula in `across()` or `map()` gets a separate score just
like a function passed to `lapply()`. S3, S4 and S7 methods are checked
individually. [See the scoring rules](scoring.md) for the supported forms.

## Count late deliveries

Suppose `days` is a numeric vector. A positive value means late. Missing
values shouldn't count.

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

The interesting lines from `knalr check late.R --explain` are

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

In R, `sum()` counts the `TRUE` values in a logical vector. The shorter
version scores **0** and makes the missing-value rule explicit.

```r
count_late <- function(days) {
  sum(days > 0, na.rm = TRUE)
}
```

Try `count_late(c(-1, 0, 3, NA))`. It should return 1. This rewrite works
because the loop only counts. Keep a loop that also records failures or has
to stop at the first overdue delivery.

## Make a permission rule easier to read

For four single, non-missing logical values, an owner or admin can edit
when the account is active and the document is unlocked.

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

Each uninterrupted run of `&&` or `||` costs one. The report shows where
the two conditions start. Reading them reveals the repeated checks.
Expressing the shared requirement once lowers the score to **2**.

```r
can_edit <- function(owner, admin, active, locked) {
  active && !locked && (owner || admin)
}
```

The parentheses matter. Try all 16 combinations of the four flags. If
`NA` is allowed, decide how to handle it before rewriting the condition.
R can treat missing values differently in `if` and `&&`.

## Calculate a mean with missing values

Suppose you want to calculate the mean price, ignoring missing values.
For an empty vector or a vector of missing values you want to return
`NA`. Negative prices should give an error.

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

Use `knalr check price.R --explain` to see how knalr scores each `if`.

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

Remove missing values once, then handle empty input and negative
prices up front. The last line now says what the function normally does.

```r
mean_price <- function(prices) {
  prices <- prices[!is.na(prices)]
  if (length(prices) == 0) return(NA_real_)
  if (any(prices < 0)) stop("Negative price")
  mean(prices)
}
```

The score drops from 6 to 2. Check that empty and all-missing inputs
still return `NA`, and negative prices still raise an error.

## Displaying a sales total in Shiny

Suppose `filtered_sales()` returns the sales for the selected stores.
A checkbox lets the user choose whether the total includes tax.

```r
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
```

knalr scores each `renderText()` expression separately. This one is
below the default limit. If you save the example in `server.R`, you can
see the score with `knalr check server.R --explain`.

```text
server.R:1:17  output$total <renderText>
  Cognitive complexity 5  (12 lines, depth 2)
  3 | if (nrow(x) > 0) {
    | ^^ +1  if
  4 |   if (input$include_tax) {
    |   ^^ +2  if inside if at 3:3
```

Only the column changes when the user ticks the box. You can handle the
empty selection first, then calculate and format the total in one place.

```r
output$total <- renderText({
  x <- filtered_sales()
  if (nrow(x) == 0) return("No sales")

  amount <- if (input$include_tax) x$gross else x$net
  sprintf("%.2f", sum(amount))
})
```

This version scores 3. Both display "No sales" for an empty selection
and "0.00" for sales that add up to zero.

## Checking a Quarto report

The [development version](setup.md#development-version) checks R chunks
in Quarto and R Markdown files. Save this as `survey.qmd`.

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

With `knalr check survey.qmd --explain`, the report points back to the
two conditions in the document.

```text
survey.qmd:4:1  <chunk estimate>
  Cognitive complexity 3  (6 lines, depth 2)
  5 | if (nrow(responses) > 0) {
    | ^^ +1  if
  6 |   if (weighted) {
    |   ^^ +2  if inside if at 5:1
```

A score of 3 is well below the limit. The `~income` formula selects a
survey variable and costs nothing. Adding another chunk leaves this
score unchanged.

## Read a pull request

In the [sales import example](setup.md#review-an-agents-edits), adding the
store filter increases the score from 12 to 16. The Git report marks the
new `if` on line 7 with `[new]`. It adds four points, the same as the
existing check for an empty data frame. This helps you tell which line
changed when several lines contribute equally to the score.

| Change | Result |
| --- | --- |
| A new function scores 16 | Flag it |
| 15 → 16 or 25 → 26 | Flag the increase |
| 14 → 15, 25 → 25 or 28 → 25 | Leave it alone |

## Ask an agent for a focused rewrite

> Run `knalr check --base HEAD`. Pick one finding and explain which inputs
> reach that line. Simplify the code while preserving the public API, errors
> and missing-value behavior. Show the before and after scores and run the
> relevant tests. Avoid splitting one hard function into a chain of pass-through helpers.

knalr cannot tell whether a calculation is correct, a fallback is appropriate
or two pieces of logic are duplicates. Keep tests for those behaviors.
See the [sales example](../README.md#example) or the
[full scoring rules](scoring.md).
