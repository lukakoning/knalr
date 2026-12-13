# Reading a knalr report

Start with `knalr check R --explain` in a package, or give it a script such
as `knalr check analysis.R --explain`. A score estimates how many decisions
you have to keep in mind to follow one function. A higher score is a reason
to read that function more closely.

In `late.R:5:7  +3  if`, the decision starts on line 5, column 7. It adds
three points because it sits inside two other decisions or loops.

## What to look for

| What you see | Why it matters | What to try |
| --- | --- | --- |
| A costly `if` deep inside other checks | You have to remember every condition above it. | Handle an empty input or invalid value early. |
| A loop with several checks inside | The reader has to follow both the iteration and the branches. | See whether a familiar R function already expresses the calculation. |
| Several `&&` and `\|\|` entries | Switching between “all” and “any” can obscure the rule. | Name the shared condition or express the rule once. |
| A high score inside a short function | The work may be inside a callback passed to `lapply()` or `purrr::map()`. | Look at the callback's own line and score. |
| `redundant-forwarder` or `forwarding-chain` | One or more helpers pass every argument through unchanged. | Trace the names in the report. Can the caller use the last function directly? |
| `<script>` | Decisions occur outside functions. | Check the script's main steps, especially loops that do several jobs. |

The score starts at zero. An `if`, loop or direct `switch()` costs one point
plus the number of enclosing control-flow bodies. Each direct `else if` or
final `else` costs one. Braces, early returns, ordinary function calls and
pipes add nothing on their own. An anonymous function starts a fresh score.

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
late.R:1:15  count_late  score 6
  3:3  +1  for
  4:5  +2  if
  5:7  +3  if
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
edit.R:1:13  can_edit  score 4
  2:3  +1  if
  2:14  +1  &&
  3:3  +1  if
  3:14  +1  &&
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

## Read a pull request

With a limit of 15, a reviewer might see

```text
R/import.R:12:15  read_batch  13 -> 17  [Increased]  above 15
  28:9  +4  if
```

Start at line 28. Could a bad row be handled before the other checks?
The highlighted point is the largest extra charge of its kind and cost.
Several branches can have the same cost, so check the surrounding code too.

| Change | Result |
| --- | --- |
| A new function scores 16 | Flag it |
| 15 → 16 or 25 → 26 | Flag the increase |
| 14 → 15, 25 → 25 or 28 → 25 | Leave it alone |
| A helper now just passes arguments to another function | Show a review note, regardless of score |

A wrapper may preserve an API that other people use. knalr looks for a
single direct call with matching parameters and defaults, within one folder.
It skips exported wrappers declared in a package's `NAMESPACE`, possible
methods, `...`, cycles and uncertain targets. With `exportPattern()`, it
leaves the package's wrappers alone. A helper that validates input, changes a
default or transforms an argument has a purpose this check won't question.

## Ask an agent for a focused rewrite

> Run `knalr check --base HEAD`. Pick one finding and explain which inputs
> reach that line. Simplify the code while preserving the public API, errors
> and missing-value behavior. Show the before and after scores and run the
> relevant tests. Explain any wrappers you keep.

knalr cannot tell whether a calculation is correct, a fallback is appropriate
or two pieces of logic are duplicates. Keep tests for those behaviors.
[See the two introductory rewrites](../README.md#two-examples) or the
[full scoring rules](scoring.md).
