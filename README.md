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

Run this command in your project folder to check its R files.

```sh
knalr check
```

From R, use `system2("knalr", "check")`.

You can add `knalr check` to your [agent instructions](docs/setup.md#review-an-agents-edits)
and ask the agent to simplify flagged changes and rerun the tests.

Use [GitHub Actions](docs/setup.md#github-pull-requests) to check pull requests
or [testthat](docs/setup.md#optional-testthat-check) to enforce a complexity
limit in your R package.

## Example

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

See [how knalr scores other R examples](docs/scoring.md).

## How does knalr relate to jarl?

Use [jarl](https://jarl.etiennebacher.com/) alongside knalr.
jarl is an R linter with rules for common mistakes and inefficient code.
For example, it flags `x == NA` and suggests `is.na(x)`.

jarl's optional [cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
estimates the number of paths through a function. knalr gives more weight
to nested conditions and loops.

Both versions of [`read_sales()`](#example) check the same conditions and
score 10 in jarl 0.7.1. The knalr score drops from 16 to 9 because the
second version has less nesting.

In a Shiny app, jarl 0.7.1 counts `if` statements inside `reactive()` and
`renderText()` towards the score of the surrounding `server()` function.
knalr scores each of these expressions separately, so you can see which
[Shiny output](docs/scoring.md#displaying-a-sales-total-in-shiny) or reactive
expression might need simplifying.

knalr also counts nested calls to `ifelse()`, `dplyr::if_else()` and
`data.table::fifelse()`. See the [R-specific scoring rules](docs/scoring.md#vectorised-choices)
and the [comparison across 30 R packages](docs/research/evaluation/README.md).
