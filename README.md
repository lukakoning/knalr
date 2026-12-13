# knalr

**Find R code that's hard to follow before you merge it.** knalr points to
the specific conditions and loops that make a function hard to read. Use it to review your own code or a change made by a coding agent.

## Add it to your project

Run this once in the R console at the root of your GitHub project.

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
price.R:1:15  mean_price  score 6
  2:3  +1  if
  3:5  +2  if
  4:7  +3  if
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

### Does this need a whole branch?

**Before** · For a single, non-missing order total, both branches repeat
the result of the comparison.

```r
has_discount <- function(amount) {
  if (amount >= 100) {
    return(TRUE)
  } else {
    return(FALSE)
  }
}
```

**What knalr reports** · Run `knalr check discount.R --explain`.

```text
discount.R:1:17  has_discount  score 2
  2:3  +1  if
  4:5  +1  else
```

**After** · Return the comparison itself. This scores **0**.

```r
has_discount <- function(amount) amount >= 100
```

Check the input contract first. The shorter version propagates `NA` and
accepts vectors, which would change behavior if the old function used
`if` to reject those inputs. knalr never runs or rewrites your R code.

## Review a change locally

| I want to… | Run in a terminal |
| --- | --- |
| Check a package's R code | `knalr check R` |
| See where each point comes from | `knalr check R --explain` |
| Review edits since the last commit | `knalr check --base HEAD` |
| Check exactly what I'm about to commit | `knalr check --staged` |

For an agent, try asking it to **explain the highest-scoring change, simplify
one thing, and rerun the tests**. A lower score alone can't tell you whether
the answers are still right.

[More R examples](docs/checks.md) · [Setup and command reference](docs/setup.md) · [Scoring rules](docs/scoring.md) · [Research](docs/research/README.md) · [Plan](docs/plan.md)
