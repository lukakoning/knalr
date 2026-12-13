# knalr

**Find R code that's hard to follow before you merge it.** knalr points to
decisions buried inside other decisions and helpers that just pass arguments
along. Use it to review your own code or a change made by a coding agent.

## Add it to your project

Run this once in the R console at the root of your GitHub project.

```r
usethis::use_github_action(
  url = "https://github.com/lukakoning/knalr/blob/main/examples/knalr.yaml"
)
```

Commit the generated workflow and push it to GitHub. On each pull request,
knalr flags **new or increased scores above 15** and new chains of unnecessary
calls. Existing high scores can stay put while you work on something else.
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

### Do we need three functions to calculate one total?

**Before** · An agent extracted two helpers. To see the calculation you
now have to open three functions.

```r
calculate_total <- function(price, qty) sum_items(price, qty)
sum_items <- function(price, qty) order_total(price, qty)
order_total <- function(price, qty) sum(price * qty)
```

**What knalr reports** · `knalr check orders.R` spots the extra calls even
though each function scores zero.

```text
orders.R:1:20  calculate_total -> sum_items -> order_total  [forwarding-chain]
  2 arguments passed unchanged. Could callers use order_total() directly?
```

**After** · If all three are internal, update callers to use `order_total()`
and keep just the calculation.

```r
order_total <- function(price, qty) sum(price * qty)
```

Keep a wrapper when other people rely on its name or it does useful work.
knalr suggests what to review. It never rewrites or runs your R code.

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
