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

These installers and the [example GitHub Action](examples/knalr.yaml)
use the published CLI **0.6.0**. The examples on this branch describe
**0.7.0-dev**. To try the new scoring rules, notebook diagnostics,
`--summary` and editor input, build from this checkout with Rust 1.94 or later.

```sh
cargo build --release --locked
target/release/knalr check . --summary
```

For the released version, choose one of the following methods.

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

By default, knalr flags scores above 15. You can set limits per unit or
exclude files in [`knalr.toml`](docs/setup.md#project-settings).

You can also [ask your coding agent](docs/setup.md#review-an-agents-edits)
to run `knalr check .` and simplify any code it flags.

To flag complex code in pull requests, you can run knalr in CI with
[GitHub Actions](docs/setup.md#github-pull-requests).

For an R package, you can add a [testthat test](docs/setup.md#optional-testthat-check)
that fails when the code exceeds your complexity limit.

## What a passing check means

By default, findings are advisory. Use `knalr check . --fail` to return
exit 1 for a score above its limit. Exit 2 means invalid input or an
incomplete check. Keep running R's own parser and tests. knalr reads
source without executing it, so it can miss invalid R and cannot resolve
dynamic chunk options. Inline R and explicitly disabled chunks are skipped.

A Git comparison checks changed files. Uncertain matches need review
even when the check passes. In development builds, moving a passing
function into a category with a stricter limit can also fail the check.
See [exit codes and Git matching](docs/setup.md#command-reference)
and [the JSON reports](docs/setup.md#json-for-coding-agents).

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
  The for at 4:3 adds 1 nesting point to each of 4 decisions.
```

The filter on line 8 adds four points because it sits inside a loop and
two other `if` statements. Using `next` to skip invalid files leaves
the filter inside just the loop.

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

knalr also takes into account some R-specific patterns that jarl does not.
For example, jarl scores a Shiny `server()` as a single function,
while knalr scores each recognised Shiny output block and reactive
expression separately.

See the [scoring rules](docs/scoring.md) for more information on how knalr
calculates cognitive complexity scores and how they differ from jarl's cyclomatic complexity scores.

## Licence

knalr is available under the [MIT licence](LICENSE). See the
[contributing guide](CONTRIBUTING.md) to run the tests or propose a rule.
