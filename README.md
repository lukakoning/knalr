# knalr

[![CI](https://github.com/lukakoning/knalr/actions/workflows/ci.yml/badge.svg)](https://github.com/lukakoning/knalr/actions/workflows/ci.yml)

knalr is a command-line tool for assessing the cognitive complexity of R
code. It was inspired by [complexipy](https://github.com/rohaquinlop/complexipy),
a similar tool for Python.

AI coding agents are increasingly popular for writing R code, but the code
they generate can be hard to follow. This is especially noticeable after
a few rounds of edits, when agents tend to keep adding small bits of code
without simplifying what's already there. Over time, the code becomes
more complex and harder to maintain.

To keep agents (and humans) in check, you can run `knalr check`. It
calculates a cognitive complexity score for each function and a separate
score for the code outside functions in each R file. The report shows
which parts of your code may be too complex. knalr uses the R parser
from [Air](https://github.com/posit-dev/air), so it's fast too.

## Installation

Choose one of the following installation methods.

```r
# R console
source("https://raw.githubusercontent.com/lukakoning/knalr/main/install.R")
```

```powershell
# Windows (PowerShell)
Invoke-RestMethod https://raw.githubusercontent.com/lukakoning/knalr/main/install.ps1 | Invoke-Expression
```

```sh
# Linux and macOS (Bash or zsh)
curl -fsSL https://raw.githubusercontent.com/lukakoning/knalr/main/install.sh | sh
```

```sh
# uv
uv tool install git+https://github.com/lukakoning/knalr
```

See the [installation instructions](docs/setup.md#run-locally) for supported
systems and how to add knalr to your PATH.

## Usage

To check the functions in an R package, run `knalr check R` in the
Terminal tab in RStudio or Positron. You can also run the same check
from R with `system2("knalr", c("check", "R"))`.

If you use Git, you can ask your coding agent to do the following
before committing its changes.

> Run `knalr check --base HEAD` and simplify any functions you made
> unnecessarily complicated. Run the tests again after making changes.

With [`--base HEAD`](docs/setup.md#review-an-agents-edits), knalr compares
your R code with the last commit. It reports functions with a cognitive
complexity score above 15 if they're new or their score has increased.

### Reading monthly sales files

Suppose you have a function in `sales.R` that combines monthly CSV files.
It skips missing files and files without a `store` column, with a warning
in either case. You ask a coding agent to add an optional `stores` argument
so you can import sales for a selection of stores.

```r
read_sales <- function(files, stores = NULL) {
  sales <- list()
  for (path in files) {
    if (file.exists(path)) {
      x <- read.csv(path)
      if ("store" %in% names(x)) {
        if (!is.null(stores)) {
          x <- x[x$store %in% stores, , drop = FALSE]
        }
        if (nrow(x) > 0) {
          x$source <- basename(path)
          sales[[path]] <- x
        }
      } else {
        warning("Missing store column in ", path)
      }
    } else {
      warning("File not found: ", path)
    }
  }
  dplyr::bind_rows(sales)
}
```

Running `knalr check sales.R` gives the following report.

```text
sales.R:1:15  read_sales
  Cognitive complexity 16 exceeds the limit of 15  (22 lines, depth 4)
   6 | if ("store" %in% names(x)) {
     | ^^ +3  if inside if at 4:5
   7 |   if (!is.null(stores)) {
     |   ^^ +4  if inside if at 6:7
     | …
  10 |   if (nrow(x) > 0) {
     |   ^^ +4  if inside if at 6:7
  … 4 more (use --explain)
```

The filter on line 7 adds four points because it sits inside a loop and
two other `if` statements. With `next`, you can warn and skip to the
next file as soon as a check fails. The store filter then only needs
to be inside the loop.

```r
read_sales <- function(files, stores = NULL) {
  sales <- list()
  for (path in files) {
    if (!file.exists(path)) {
      warning("File not found: ", path)
      next
    }

    x <- read.csv(path)
    if (!"store" %in% names(x)) {
      warning("Missing store column in ", path)
      next
    }

    if (!is.null(stores)) x <- x[x$store %in% stores, , drop = FALSE]
    if (nrow(x) == 0) next

    x$source <- basename(path)
    sales[[path]] <- x
  }
  dplyr::bind_rows(sales)
}
```

Both versions have 22 lines. The score drops from 16 to 9.

<details>
<summary>Displaying a sales total with or without tax in Shiny</summary>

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
server.R:1:17  <renderText>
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

</details>

See [more R examples](docs/checks.md).

## GitHub Actions

To check pull requests, run the following in your R project and commit
the resulting workflow file.

```r
usethis::use_github_action(
  url = "https://github.com/lukakoning/knalr/blob/main/examples/knalr.yaml"
)
```

By default the [GitHub Action](docs/setup.md#github-pull-requests) gives a
warning for new or increased scores above 15. You can also use
[testthat](docs/setup.md#optional-testthat-check) to check the entire package.

## How does knalr relate to Jarl?

[Jarl](https://jarl.etiennebacher.com/rules/cyclomatic_complexity) checks
cyclomatic complexity, which gives an indication of the number of paths
through a function. knalr gives more weight to nested conditions and loops.

Jarl 0.7.1 gives both versions of [`read_sales()`](#reading-monthly-sales-files)
a score of 10. Both check the same conditions. The difference in the
knalr scores (16 and 9) reflects how those checks are nested.

See the [scoring rules](docs/scoring.md) and the
[comparison across 30 R packages](docs/research/evaluation/README.md).
