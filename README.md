# knalr

[![CI](https://github.com/lukakoning/knalr/actions/workflows/ci.yml/badge.svg)](https://github.com/lukakoning/knalr/actions/workflows/ci.yml)

knalr is a command-line tool for assessing the cognitive complexity of R
code. It was inspired by [complexipy](https://github.com/rohaquinlop/complexipy),
a similar tool for Python.

AI coding agents are increasingly popular for writing R code, but the code
they generate can be difficult to follow. For example, an agent may add
another nested `if` statement each time you ask it to handle an additional
case in a function.

To keep these agents in check, you can have them run knalr after editing
an R package or script. knalr shows which functions have become more
complex and which lines contributed most to the increase.

## Installation

Choose one of the following installation methods.

```r
# R console
source("https://raw.githubusercontent.com/lukakoning/knalr/ac34a8859d11837393dfe8f75370b1386ef4817b/install.R")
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

### Example

Suppose you have a function in `days.R` which labels days 1 to 5 as
Monday to Friday and both days 6 and 7 as "Weekend". You ask your coding
agent to distinguish between Saturday and Sunday. It adds another
`ifelse()` to the function.

```r
day_name <- function(day) {
  ifelse(day == 1, "Mon",
    ifelse(day == 2, "Tue",
      ifelse(day == 3, "Wed",
        ifelse(day == 4, "Thu",
          ifelse(day == 5, "Fri",
            ifelse(day == 6, "Sat", "Sun")
          )
        )
      )
    )
  )
}
```

Running `knalr check days.R` gives the following report.

```text
days.R:1:13  day_name
  Cognitive complexity 21 exceeds the limit of 15  (13 lines, depth 6)
  5 | ifelse(day == 4, "Thu",
    | ^^^^^^ +4  ifelse inside ifelse at 4:7
  6 |   ifelse(day == 5, "Fri",
    |   ^^^^^^ +5  ifelse inside ifelse at 5:9
  7 |     ifelse(day == 6, "Sat", "Sun")
    |     ^^^^^^ +6  ifelse inside ifelse at 6:11
  … 3 more (use --explain)
  Tip  Try a flat case_when() or a lookup table. Check missing values and result types.
```

The additional `ifelse()` brings the score from 15 to 21. It adds 6
points because you have to keep track of the five preceding conditions
to understand when it applies.

In R you can use the day numbers to index a vector of weekday names.

```r
day_name <- function(day) {
  labels <- c("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
  labels[day]
}
```

Both versions give the same result for `day_name(1:7)`. The second scores 0.
For other inputs they can differ, e.g. `day_name(8)` now returns `NA`
instead of `"Sun"`. See [more R examples](docs/checks.md).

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

For example, replacing [six nested `if` statements](docs/research/evaluation/patterns.R#L4-L14)
with early returns lowered the knalr score from 21 to 6. The score in
Jarl 0.7.1 went up from 7 to 13, as Jarl also counts the extra returns.

See the [scoring rules](docs/scoring.md) and the
[comparison across 30 R packages](docs/research/evaluation/README.md).
