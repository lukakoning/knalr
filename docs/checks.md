# Reading a knalr report

Start with `knalr check R` in a package or `knalr check analysis.R` for a script. A score estimates how many decisions
you have to keep in mind to follow one function. A higher score is a reason
to read that function more closely.

For a finding you see up to three lines and one idea to try. The line count
includes comments and blank lines. Depth tells you how many decisions or
loops are nested at the deepest point. Only the score can trigger a finding.
Use `--explain` to see every point in source order, even below the limit.

In `5:7  +3  if inside if` in the first example, the decision starts on line 5, column 7. It adds
three points because it sits inside two other decisions or loops.

## What to look for

| What you see | Why it matters | What to try |
| --- | --- | --- |
| A costly `if` deep inside other checks | You have to remember every condition above it. | Handle an empty input or invalid value early. |
| A loop with several checks inside | The reader has to follow both the iteration and the branches. | See whether a familiar R function already expresses the calculation. |
| Several `&&` and `\|\|` entries | Switching between “all” and “any” can obscure the rule. | Name the shared condition or express the rule once. |
| Nested `ifelse()` or `if_else()` calls | Each fallback opens another choice. | Try indexing a vector or laying out the rules with `case_when()`. Test missing values and types. |
| A `handler` in `tryCatch()` | An error or warning has its own recovery path. | Check for repeated recovery steps. |
| A high score inside a short function | The work may be inside a callback passed to `lapply()` or `purrr::map()`. | Look at the callback's own line and score. |
| `<script>` | Decisions occur outside functions. | Check the script's main steps, especially loops that do several jobs. |

The score starts at zero. An `if`, loop, `switch()`, `ifelse()`, `if_else()` or
named `tryCatch()` handler costs one point
plus the number of enclosing control-flow bodies. Each direct `else if` or
final `else` costs one. Calling a function recursively adds one point once. Braces, early returns, ordinary function calls and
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
late.R:1:15  count_late  score 6  (9 lines, depth 3)
  3:3  +1  for  | for (day in days) {
  4:5  +2  if inside for  | if (!is.na(day)) {
  5:7  +3  if inside if  | if (day > 0) n <- n + 1L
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
edit.R:1:13  can_edit  score 4  (5 lines, depth 1)
  2:3  +1  if  | if (active && owner && !locked) return(TRUE)
  2:14  +1  &&  | if (active && owner && !locked) return(TRUE)
  3:3  +1  if  | if (active && admin && !locked) return(TRUE)
  3:14  +1  &&  | if (active && admin && !locked) return(TRUE)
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

With a limit of 15, a reviewer might see these first two lines

```text
R/import.R:12:15  read_batch  13 -> 17  [Increased]  above 15  (30 lines, depth 4)
  28:9  +4  if inside if  [new]  | if (is.na(row$id)) next
```

Start at line 28. Could a bad row be handled before the other checks?
`[new]` marks the largest extra cost. knalr matches unchanged lines first.
Several branches can have the same cost, so check the surrounding code too.

| Change | Result |
| --- | --- |
| A new function scores 16 | Flag it |
| 15 → 16 or 25 → 26 | Flag the increase |
| 14 → 15, 25 → 25 or 28 → 25 | Leave it alone |

## Ask an agent for a focused rewrite

> Run `knalr check --base HEAD`. Pick one finding and explain which inputs
> reach that line. Simplify the code while preserving the public API, errors
> and missing-value behavior. Show the before and after scores and run the
> relevant tests. Avoid splitting one hard function into a chain of pass-through helpers.

knalr cannot tell whether a calculation is correct, a fallback is appropriate
or two pieces of logic are duplicates. Keep tests for those behaviors.
[See the two introductory rewrites](../README.md#two-examples) or the
[full scoring rules](scoring.md).
