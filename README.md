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

You can also add `knalr check` to your [agent instructions](docs/setup.md#review-an-agents-edits).
If a function the agent changed scores above 15, ask it to simplify the
function and rerun knalr and your tests.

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

See [more R examples](docs/checks.md), including
[how to simplify a Shiny output](docs/checks.md#displaying-a-sales-total-in-shiny).

## GitHub Actions

To check pull requests, run the following in your R project and commit
the resulting workflow file.

```r
usethis::use_github_action(
  url = "https://github.com/lukakoning/knalr/blob/main/examples/knalr.yaml"
)
```

The [GitHub Action](docs/setup.md#github-pull-requests) warns about new or
increased scores above 15. Set `fail: 'true'` in the workflow to make these
warnings fail the check.

## testthat

If your R package uses testthat, run this once to add a
[complexity test](docs/setup.md#optional-testthat-check).

```r
usethis::use_github_file(
  "lukakoning/knalr",
  "examples/test-knalr.R",
  save_as = "tests/testthat/test-knalr.R"
)
```

The test fails if any code in `R/` scores above 15. It skips on CRAN and
when knalr or the package sources are unavailable.

## How does knalr relate to jarl?

[jarl](https://jarl.etiennebacher.com/rules/cyclomatic_complexity) checks
cyclomatic complexity, which estimates the number of paths through a
function. knalr gives more weight to nested conditions and loops.

Both versions of [`read_sales()`](#reading-monthly-sales-files) check the same
conditions and score 10 in jarl 0.7.1. The knalr score drops from 16 to 9
because the second version has less nesting.

See the [scoring rules](docs/scoring.md) and the
[comparison across 30 R packages](docs/research/evaluation/README.md).
