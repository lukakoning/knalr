# knalr

**Find R code that's hard to follow before you merge it.** Run `knalr check R`
to measure cognitive complexity and see which conditions and loops contribute
most to each flagged function's score.

## Why use knalr alongside Jarl?

[Jarl's cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
helps you ask **“How many paths through this function might need testing?”**
knalr asks **“How many earlier decisions do I have to remember to understand
this line?”**

Here’s what happened when we rewrote [six nested checks](docs/research/evaluation/patterns.R#L4-L14)
as early returns. The results matched for all 64 combinations of `TRUE` and `FALSE`.

| Same checks, different structure | Jarl 0.7.1 | knalr 0.3.0 |
| --- | ---: | ---: |
| Six nested `if` statements | 7 | **21** |
| Six `if` statements with early returns | 13 | **6** |

Jarl counts the extra exits. knalr gives the nested checks 1 + 2 + 3 + 4 + 5 + 6
points because each one depends on every check above it. With early returns,
each check costs one point.

knalr also catches nesting in vectorized R code. The [`ifelse()` example below](#could-a-lookup-replace-these-choices)
scores **21** in knalr. Jarl reported no cyclomatic finding even with its limit set to 1.

**Reviewing a coding agent’s edits?** Run `knalr check --base HEAD`. It flags
new or increased scores above the limit and marks the biggest added cost.
Keep Jarl for linting and identifying paths that deserve tests.

## Try it in R

Run these lines in the R console from your package folder. For a script,
replace `"R"` with its filename.

```r
source("https://raw.githubusercontent.com/lukakoning/knalr/ac34a8859d11837393dfe8f75370b1386ef4817b/install.R")
system2("knalr", c("check", "R"))
```

The [installer](install.R) verifies the download and makes knalr available
in this R session. [Setup](docs/setup.md#run-locally) covers supported
systems and how to use `knalr` in a terminal.

## Check pull requests

You can use the GitHub Action without installing knalr locally. Run this
once in the R console at the root of your GitHub project.

```r
usethis::use_github_action(
  url = "https://github.com/lukakoning/knalr/blob/main/examples/knalr.yaml"
)
```

Commit the generated workflow and push it to GitHub. On each pull request,
knalr flags **new or increased scores above 15**. Existing high scores can stay put while you work on something else.
Findings are advisory by default.

[Run locally](docs/setup.md#run-locally) · [Use testthat](docs/setup.md#optional-testthat-check) · [See what knalr checks](docs/checks.md)

## Two examples

Start with `knalr check R` for a package or `knalr check analysis.R` for a
script. The score rises as decisions pile up, especially inside other
checks. Length and depth help you read a finding. Only the score has a limit.
knalr reads your code without running or rewriting it.

### Can we handle the exceptions first?

**Before** · To find the average price, you have to follow three nested
checks. Each one adds another condition to keep in mind.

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

**What knalr reports** · Run `knalr check price.R --explain` to see even
small scores. The first number on each line is the line number in your file.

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

**After** · Remove missing values once, then handle empty input and negative
prices up front. The last line now says what the function normally does.

```r
mean_price <- function(prices) {
  prices <- prices[!is.na(prices)]
  if (length(prices) == 0) return(NA_real_)
  if (any(prices < 0)) stop("Negative price")
  mean(prices)
}
```

The score drops **from 6 to 2**. Check that empty and all-missing inputs
still return `NA`, and negative prices still raise an error.

### Could a lookup replace these choices?

**Before** · Suppose the input contains day numbers from 1 to 7, starting
on Monday. Each extra `ifelse()` puts the next choice one level deeper.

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

**What knalr reports** · Run `knalr check days.R`. Six decisions cost
1 + 2 + 3 + 4 + 5 + 6. The default report shows the three biggest costs.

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

**After** · Use the day numbers as positions in a vector. This scores **0**.

```r
day_name <- function(day) {
  labels <- c("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
  labels[day]
}
```

Try `day_name(c(7L, 1L, 3L))` with both versions. Both give Sunday, Monday
and Wednesday. This rewrite assumes a nonempty vector of valid day numbers.
For instance, 8 used to give Sunday and now gives `NA`. Decide how to handle
invalid input before making that change.

## Review a change locally

| I want to… | Run in a terminal |
| --- | --- |
| Check a package's R code | `knalr check R` |
| See where each point comes from | `knalr check R --explain` |
| Review edits since the last commit | `knalr check --base HEAD` |
| Check exactly what I'm about to commit | `knalr check --staged` |

### Give your coding agent a review step

With knalr on PATH, add this to your project’s `AGENTS.md`.

```markdown
Before editing R code, record `git rev-parse HEAD` and run `knalr check --base HEAD`.
Note existing edits and leave the user's work alone.
Before committing, run `knalr check --base <starting-commit>`.
For each new finding you caused, explain which decision added the most to
the score. Try one simpler version if it makes the code easier to follow.
Run the relevant tests and check again. Report remaining findings and errors.
```

[See a worked review](docs/setup.md#review-an-agents-edits) with the weekday
example above.

[More R examples](docs/checks.md) · [Setup and command reference](docs/setup.md) · [Scoring rules](docs/scoring.md) · [Research](docs/research/README.md) · [Plan](docs/plan.md)
