# knalr

[![CI](https://github.com/lukakoning/knalr/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/lukakoning/knalr/actions/workflows/ci.yml)
![Experimental](https://img.shields.io/badge/lifecycle-experimental-orange.svg)

knalr is a command-line tool for assessing the cognitive complexity of R
code. It was inspired by [complexipy](https://github.com/rohaquinlop/complexipy),
a similar tool for Python.

AI coding agents are increasingly popular for writing R code, but the code
they generate can be hard to follow. This is especially noticeable after
a few rounds of edits, when agents tend to keep adding small bits of code
without simplifying what's already there. Over time, the code becomes
more complex and harder to maintain.

To keep agents (and humans) in check, you can run `knalr check .`. It
calculates a cognitive complexity score for each function and a separate
score for the code outside functions in each R file. The report shows
which parts of your code may be too complex. knalr uses the R parser
from [Air](https://github.com/posit-dev/air), so it's fast too.

> knalr was developed with AI as an experiment. Scoring rules may change
> between releases.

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

The R, PowerShell and shell installers try to add knalr to your PATH.
See the [installation instructions](docs/setup.md#run-locally) for details.

## Usage

Run this command in a terminal in your project folder to check its R files:

```sh
knalr check .
```

Or run it from your R console:

```r
system("knalr check .")
```

By default, knalr flags scores above 15. Use this as a starting point
for review. A low score can still hide interactions between callbacks
or order-dependent business rules. You can change the limit or
exclude files in [`knalr.toml`](docs/setup.md#project-settings).

You can also [ask your coding agent](docs/setup.md#review-an-agents-edits)
to run `knalr check .` and simplify any code it flags.

To flag complex code in pull requests, you can run knalr in CI with
[GitHub Actions](docs/setup.md#github-pull-requests).

For an R package, you can add a [testthat test](docs/setup.md#optional-testthat-check)
that fails when the code exceeds your complexity limit.

## Example

Suppose you have a function in `sales.R` that combines monthly CSV files.
It skips missing files and files without a `store` column, with a warning
in either case. You've asked a coding agent to add an optional `stores` argument
so you can import sales for a selection of stores.

```r
# sales.R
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
sales.R:2:15  read_sales
  Cognitive complexity 16 exceeds the limit of 15  (22 lines, depth 4)
  7 base points + 9 nesting points = 16
   7 | if ("store" %in% names(x)) {
     | ^^ +3  if inside if at 5:5
   8 |   if (!is.null(stores)) {
     |   ^^ +4  if inside if at 7:7
     | …
  11 |   if (nrow(x) > 0) {
     |   ^^ +4  if inside if at 7:7
  … 4 more contributions add 5 points (use --explain)
```

The development build shows the breakdown above. Version 0.5.0 lists
the number of remaining contributions. Run `knalr check sales.R --explain`
to see every contribution in either version.

The loop adds 1 point. The four checks add 2, 3, 4 and 4. Each of the
two `else` branches adds 1, bringing the total to 16. The filter on
line 8 costs four points because it sits inside a loop and two other
`if` statements. With `next`, you can warn and skip to the
next file as soon as a check fails. The store filter then only needs
to be inside the loop.

```r
# sales.R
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

Both versions have 22 lines. The loop and four checks now cost
**1 + 4 × 2 = 9**. Shallower nesting saves five points. Removing
the two `else` branches saves another two.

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

knalr also takes into account some R-specific patterns that jarl does not.
For example, jarl scores a Shiny `server()` as a single function,
while knalr scores each recognised Shiny output block and reactive
expression separately.

See the [scoring rules](docs/scoring.md) for more information on how knalr
calculates cognitive complexity scores and how they differ from jarl's cyclomatic complexity scores.
