# How knalr scores R code

knalr gives each **unit** of R code its own score. A **rule** determines
how many points a decision adds to that unit. In `knalr.toml`, use
[`[limits]` to set the maximum score for a unit](#unit-limits) and
[`[weights]` to change the points a rule adds](#rule-weights).

Run `knalr check file.R --explain` to see the individual contributions.
With the default limit, **15 passes and 16 is flagged**. A file check
shows every score above the limit. A [Git comparison](setup.md#command-reference)
flags new or increased scores above it. A passing unit that moves to
a different unit type and exceeds its new limit also counts as a regression.
The limit is a starting point for review. Even a score of zero can hide interactions among
callbacks or rules that depend on the order of the rows in a table.

This guide covers the development build (scoring version 3).
The [0.7.0 release](https://github.com/lukakoning/knalr/blob/v0.7.0/docs/scoring.md)
supports `[limits]` but rejects `[weights]`. The example reports below
use default settings and omit the file summary.

## Reading a score

By default each contribution starts at **1 point**. Some decisions add a further
point for each enclosing level. The short report [defaults to three](setup.md#report-settings)
contributions and tells you how many points the others add. The
[README example](../README.md#example) has 7 contributions plus 9 points
for nesting, giving 16. For findings with at least two decisions sharing a
nesting level, the report identifies the level contributing the most points.
Its subtotal is included in the score. It is not a guaranteed saving.

When a finding has a tip, its location appears in the highlights and
in JSON as `suggestion_at`. A Git tip applies to the highlighted change.
knalr suggests `sum()` only for a loop whose sole statement adds each
item to a running total.

Here is how fixed and nesting costs combine in a loop.

```r
process <- function(xs, strict) {
  for (x in xs) {
    if (is.finite(x) && x > 0) {
      print(log(x))
    } else if (is.na(x)) {
      if (strict) stop("missing value")
    } else {
      message("Skipping ", x)
    }
  }
}
```

```text
process.R:1:12  process
  Cognitive complexity 9  (11 lines, depth 3)
  2 | for (x in xs) {
    | ^^^ +1  for
  3 |   if (is.finite(x) && x > 0) {
    |   ^^ +2  if inside for at 2:3  (1 + 1 for nesting)
    |                    ^^ +1  && inside for at 2:3  (fixed)
    | …
  5 |   } else if (is.na(x)) {
    |          ^^ +1  else if inside for at 2:3  (fixed)
  6 |     if (strict) stop("missing value")
    |     ^^ +3  if inside else if at 5:12  (1 + 2 for nesting)
  7 |   } else {
    |     ^^^^ +1  else inside for at 2:3  (fixed)
```

In source order the points add up to **1 + 2 + 1 + 1 + 3 + 1 = 9**.
The `&&` is part of the test, so only the loop surrounds it.
The `else if` costs a fixed point, yet its body still adds one
level. That puts `if (strict)` inside two levels, for 3 points.

### From a report to knalr.toml

Suppose your team wants to flag functions above 9 and charge 2 points
for each run of `&&`. The [unit limits](#unit-limits) key for
`process()` is `function`. The [rule weights](#rule-weights) key for
the `&&` on line 3 is `short-circuit-and`.

```toml
[limits]
function = 9

[weights]
short-circuit-and = 2
```

With just the limit, `process()` scores 9 and passes. With both settings,
the `&&` on line 3 adds 2 instead of 1. The function scores **10** and
is flagged. The weight applies in every unit. A callback containing
`&&` gets the same charge but still uses its own limit.

## Index

Copy the [annotated template](../examples/knalr.example.toml) to
`knalr.toml` or keep just the entries you want to change.
Run `knalr check file.R --explain --format json` to see each unit's
`unit` value and the `kind` of each contribution.

### Unit limits

The JSON `unit` is the exact key under `[limits]`. Omitted units inherit
the top-level `max-complexity` (default 15). A score equal to the limit
passes. See [where the points go](#where-the-points-go) and
[how knalr finds project settings](setup.md#project-settings).

| `[limits]` key | What gets a separate score |
| --- | --- |
| `script` | [Top-level code in an R file](#scripts-and-functions), labelled `<script>` |
| `chunk` | [Top-level code in each R Markdown or Quarto chunk](#r-markdown-and-quarto) |
| `function` | [Each ordinary function](#scripts-and-functions), including [nested functions and their defaults](#default-arguments-and-nested-functions) |
| `callback` | [Inline functions passed to calls](#callbacks) and [recognised formula callbacks](#formula-callbacks) |
| `method` | [Recognised S3, S4 and S7 registrations, validators and R6 members](#s3-s4-s7-and-r6-methods) |
| `shiny` | [Recognised renderers, reactive expressions and observers](#shiny) |
| `test` | [Each recognised testthat test or group body](#testthat) |

### Rule weights

In a line like `+1  &&`, the report label is `&&`. In JSON, look for
`contributions[].kind`. Find that label in the second column and use
the key in the first column under `[weights]`.
For example, `else-if` controls the R branch `else if`,
`if-else` controls `dplyr::if_else()` and `ifelse` controls `base::ifelse()`.

**Depth-sensitive rules** cost `base + nesting × depth`. Both values
default to 1. Set `nesting` in `[weights]` for the shared rate. A positive
integer such as `for = 2` changes the base. Use
`for = { base = 2, nesting = 0 }` to override both for that rule.
[Enclosing depth](#what-adds-points) starts at zero in each unit.

| `[weights]` key | Report label | When the rule adds points |
| --- | --- | --- |
| `if` | `if` | [Each initial or nested condition](#nested-conditions-and-early-returns) |
| `for` | `for` | [Each `for` loop](#loops) |
| `while` | `while` | [Each `while` loop](#loops) |
| `repeat` | `repeat` | [Each `repeat` loop](#loops) |
| `switch` | `switch` | [Once for the whole selection](#switch) |
| `ifelse` | `ifelse` | [Each `base::ifelse()` call](#vectorised-choices) |
| `if-else` | `if_else` | [Each `dplyr::if_else()` call](#vectorised-choices) |
| `fifelse` | `fifelse` | [Each `data.table::fifelse()` call](#vectorised-choices) |
| `case-when` | `case_when` | [A nested `dplyr::case_when()` in a vector result or default](#case_when) |
| `replace-when` | `replace_when` | [A nested `dplyr::replace_when()` in a vector result or default](#case_when) |
| `fcase` | `fcase` | [A nested `data.table::fcase()` in a vector result or default](#case_when) |
| `handler` | `handler` | [Each named recovery handler in `tryCatch()` or `rlang::try_fetch()`](#errors-and-warnings) |
| `calling-handler` | `calling handler` | [Each named handler in `withCallingHandlers()`](#errors-and-warnings) |

**Fixed rules** cost 1 by default, regardless of depth. Each accepts
one integer. A logical run takes the weight of its first operator,
including an implicit operator represented by a comma or pipe.

| `[weights]` key | Report label | When the rule adds points |
| --- | --- | --- |
| `else-if` | `else if` | [Each further condition in a chain](#else-if-and-else) |
| `else` | `else` | [The final alternative](#else-if-and-else) |
| `short-circuit-and` | `&&` | [Each short-circuit AND run](#logical-operators) |
| `short-circuit-or` | `\|\|` | [Each short-circuit OR run](#logical-operators) |
| `vector-and` | `&` | [An explicit AND run in a mixed mask](#logical-operators) |
| `vector-or` | `\|` | [An explicit OR run in a mixed mask](#logical-operators) |
| `implicit-and` | `implicit &` | [An implicit AND run in a mixed mask](#row-filters-in-dplyr-and-datatable) |
| `implicit-or` | `implicit \|` | [An implicit OR run in a mixed mask](#row-filters-in-dplyr-and-datatable) |
| `recursion` | `recursion` | [Once per directly recursive unit](#direct-recursion) |

Setting any rule to the integer `0` removes its entire charge. Its body
still encloses other decisions. Setting `nesting = 0` removes only the
shared nesting cost. See [weight overrides](setup.md#scoring-weights)
for precedence and valid values.

[Model formulas](#model-formulas-and-survey-designs) and
[quoted code](#quoted-r-code-and-rlang) affect which decisions count.
[Pipes and data transformations](#pipes-and-data-transformations) and
other observations have no weight of their own.

[How the scores compare with jarl](#how-the-scores-compare-with-jarl)

## What adds points

Some decisions take more effort to follow when they depend on
earlier choices. For those rules, **enclosing depth** is the number
of levels you're already inside when you reach the decision. It
starts at zero.

The header shows the deepest decision or loop eligible for points,
counting the decision itself even if its weight is zero.
Logical operators and recursion never increase this
maximum. A flat case table can put a logical test in a result at
enclosing depth 1 while the header still says depth 0.
The line count includes comments, blank lines and nested definitions.
Neither measurement adds points of its own.

### Nested conditions and early returns

Nested checks make you keep several conditions in mind at once.
To understand when `log(x)` runs, you need both `x > 0` and the
outer check, `is.finite(x)`.

With the default [rule weights](#rule-weights), each `if` adds
**1 point plus 1 per enclosing level**.

```r
safe_log <- function(x) {
  if (is.finite(x)) {
    if (x > 0) return(log(x))
  }
  NA_real_
}
```

```text
nested.R:1:13  safe_log
  Cognitive complexity 3  (6 lines, depth 2)
  2 | if (is.finite(x)) {
    | ^^ +1  if
  3 |   if (x > 0) return(log(x))
    |   ^^ +2  if inside if at 2:3  (1 + 1 for nesting)
```

The report points from line 3 to the enclosing `if` on line 2,
column 3 (`2:3`). The **score** is the sum of the points, **1 + 2 = 3**.
The reported **depth** is the maximum nesting level, **2**.

An early return handles the non-finite case immediately. That lets
the next check sit at the outer level too. `return()` adds no points.

```r
safe_log <- function(x) {
  if (!is.finite(x)) return(NA_real_)
  if (x <= 0) return(NA_real_)
  log(x)
}
```

```text
guards.R:1:13  safe_log
  Cognitive complexity 2  (5 lines, depth 1)
  2 | if (!is.finite(x)) return(NA_real_)
    | ^^ +1  if
  3 | if (x <= 0) return(NA_real_)
    | ^^ +1  if
```

Moving the second `if` out of the first one's body saves one point.
Removing the braces alone would leave the score at 3.

Two consecutive checks can still depend on each other. In
`if (missing) x <- 0` followed by `if (x > 0) use(x)`, both checks
cost 1. The second test reads a value the first may change.
`--explain` links the two locations. JSON records a `dependent test`
observation at the second `if` with `related_at` pointing to the first.

The check looks for direct assignments to a name or simple `object$field`
in either branch. It skips branches with a direct exit such as `return()`
or `next`. It doesn't follow intervening statements or aliases. This is
a reading aid and adds no points.

### `else if` and `else`

An `else if` continues a list of alternatives. You can scan the
tests in order until one matches, so the chain stays at one level.

The first `if` follows the nesting rule. Each `else if` and the
final `else` add 1 point, even inside a loop. Their fixed
[`[weights]` keys](#rule-weights) are `else-if` and `else`.

```r
separator <- function(format) {
  if (format == "csv") {
    ","
  } else if (format == "tsv") {
    "\t"
  } else {
    stop("Unknown format")
  }
}
```

```text
branches.R:1:14  separator
  Cognitive complexity 3  (9 lines, depth 1)
  2 | if (format == "csv") {
    | ^^ +1  if
    | …
  4 | } else if (format == "tsv") {
    |        ^^ +1  else if
    | …
  6 | } else {
    |   ^^^^ +1  else
```

Line 4 adds 1 because the `if` continues the alternatives.
Braces, comments or parentheses around that single `if` leave the
score unchanged. If you also call `prepare()` in the block before
the `if`, the `else` adds 1 and the nested `if` adds 2.

### `switch()`

Every alternative in a `switch()` depends on the same value.
You can read the selector once and look up the matching result.

`switch()` adds 1 plus enclosing depth, regardless of the number of
alternatives. A decision in the selector stays at the surrounding
depth. The selector is always the first argument, even when a later
result is named `EXPR`. A decision in a result sits one level deeper.

```r
separator <- function(format) {
  switch(format, csv = ",", tsv = "\t", stop("Unknown format"))
}
```

```text
switch.R:1:14  separator
  Cognitive complexity 1  (3 lines, depth 1)
  2 | switch(format, csv = ",", tsv = "\t", stop("Unknown format"))
    | ^^^^^^ +1  switch
```

The [`else if` version](#else-if-and-else) tests `format` twice and
has a final `else`. Here a single `switch()` handles all three cases,
so the score drops from 3 to 1.

### Loops

A loop makes you consider what happens on the next pass as well
as the current one.

A `for`, `while` or `repeat` adds 1 plus enclosing depth and puts
the body one level deeper. `break`, `next`, `return()` and `stop()`
add no points of their own.

```r
first_finite <- function(x) {
  for (value in x) {
    if (is.finite(value)) return(value)
  }
  NA_real_
}
```

```text
loop.R:1:17  first_finite
  Cognitive complexity 3  (6 lines, depth 2)
  2 | for (value in x) {
    | ^^^ +1  for
  3 |   if (is.finite(value)) return(value)
    |   ^^ +2  if inside for at 2:3  (1 + 1 for nesting)
```

The loop adds 1 and the nested `if` adds 2, regardless of the
length of `x`.

The same calculation gives `repeat { if (done()) break }` a score
of 3. In `while (!done()) work()` the test is part of the loop
header, so the score is 1. Decisions in a `while` test or the sequence
of a `for` also stay at the surrounding depth.

### Direct recursion

A recursive call takes you back into a function before the current
call finishes. That cycle is the same whether the function calls
itself once or several times.

knalr adds 1 fixed point for the first direct call to the function
by its assigned name or through [`Recall()`](https://stat.ethz.ch/R-manual/R-devel/library/base/html/Recall.html).
Using both forms still costs 1. `Recall()` also counts inside an
anonymous function. knalr doesn't trace cycles through other functions.

```r
fib <- function(n) {
  if (n < 2) return(n)
  fib(n - 1) + fib(n - 2)
}
```

```text
recursion.R:1:8  fib
  Cognitive complexity 2  (4 lines, depth 1)
  2 | if (n < 2) return(n)
    | ^^ +1  if
  3 | fib(n - 1) + fib(n - 2)
    | ^^^ +1  recursion
```

Both calls on line 3 lead back to `fib()`. Together they add 1 point.
The other point comes from the stopping condition.

### Logical operators

The [rule weights](#rule-weights) distinguish short-circuit runs
(`short-circuit-and`, `short-circuit-or`), explicit vector runs
(`vector-and`, `vector-or`) and implicit runs (`implicit-and`, `implicit-or`).

#### Short-circuit operators `&&` and `||`

With `&&` and `||`, one result determines whether R evaluates
the next test. A sequence of `&&` checks reads as a single list of
requirements. Switching to `||` introduces alternatives.

knalr adds 1 point per uninterrupted run of the same operator.
Parentheses alone don't start a run. Calls, a negated group or a
switch to vector operators separate short-circuit groups. For example,
`a && test(b && c)` has one run outside the call and one inside.
Logical operators never increase nesting depth.

```r
can_edit <- function(active, locked, owner, admin) {
  active && !locked && (owner || admin)
}
```

```text
logic.R:1:13  can_edit
  Cognitive complexity 2  (3 lines, depth 0)
  2 | active && !locked && (owner || admin)
    |        ^^ +1  &&
    |                             ^^ +1  ||
```

The two `&&` operators form one run. The `||` starts a second,
giving 2 points at depth zero.

#### Vectorised conditions with `&` and `|`

The vector operators `&` and `|` combine results element by element.
With only `&`, every condition must hold. With only `|`, any one
suffices. Mixing the two forces you to work out which conditions
belong together.

knalr adds 1 point per run only when an expression mixes `&` and `|`.
A single `!` keeps the vector group together. Both `a & (b | c)` and
`a & !(b | c)` cost 2. In `a & !any(b | c)`, the call to `any()`
separates the two single-operator expressions, so the score is zero.
Potential [injections](#quoted-r-code-and-rlang) using `!!` or `!!!` also
start a separate group.

```r
eligible <- function(age, income, student) {
  (age >= 65 & income < 30000) | (student & income < 15000)
}
```

```text
masks.R:1:13  eligible
  Cognitive complexity 3  (3 lines, depth 0)
  2 | (age >= 65 & income < 30000) | (student & income < 15000)
    |            ^ +1  &
    |                              ^ +1  |
    |                                         ^ +1  &
```

The operators appear in the order `&`, `|`, `&`. Naming each group
lets you read its income limit separately.

```r
eligible <- function(age, income, student) {
  senior_rate <- age >= 65 & income < 30000
  student_rate <- student & income < 15000
  senior_rate | student_rate
}
```

```text
named.R:1:13  eligible
  Cognitive complexity 0  (5 lines, depth 0)
```

The rules are unchanged. Each expression now uses only one kind of
vector operator, so all three expressions score zero.

#### Row filters in dplyr and data.table

With the default weights, a filter scores the same whether you spell
“and” with a comma in `dplyr::filter()` or with `&` in data.table.

knalr treats commas between predicates as `implicit &`. The same
rule applies to `filter_out()`. Options such as `.by` and `.preserve`
don't join the predicates.

```r
dplyr::filter(orders, paid, shipped | collected)
orders[paid & (shipped | collected)]
```

```text
filters.R:1:1  <script>
  Cognitive complexity 4  (2 lines, depth 0)
  1 | dplyr::filter(orders, paid, shipped | collected)
    |                           ^ +1  implicit &
    |                                     ^ +1  |
  2 | orders[paid & (shipped | collected)]
    |             ^ +1  &
    |                        ^ +1  |
```

Each line adds 2 points to the script. Line 1 uses `implicit-and`
and `vector-or`. Line 2 uses `vector-and` and `vector-or`. To keep
the two spellings equivalent, give `implicit-and` and `vector-and`
the same weight. Removing the parentheses on line 2 would let unpaid,
collected orders through without changing the score.

In `when_all()` and `when_any()`, knalr treats the separators as
`&` and `|` respectively. When a pipe supplies the first predicate,
the marker for the implicit operator appears on the pipe. Both
`a |> when_all(b | c)` and `when_all(a, b | c)` score 2.

An explicit multi-column selection in `if_any()` or `if_all()` also
joins an enclosing mask. For example, `filter(orders, paid, if_any(c(shipped, collected)))`
scores 2, just like the filter above. The selection must use `c()`
with at least two distinct column names or strings. A selector such as
`starts_with("paid")` can match any number of columns and adds no
implicit operator. A predicate callback keeps its own score.

### Vectorised choices

#### `ifelse()`, `if_else()` and `fifelse()`

Choosing a value for each row can involve the same reasoning as an
`if`. To understand a choice inside a result, you need to remember
which condition selected it.

Each call adds 1 plus enclosing depth. The test stays at the
surrounding depth. Results sit one level deeper. The corresponding
[`[weights]` keys](#rule-weights) are `ifelse`, `if-else` and `fifelse`.

```r
status <- function(days) {
  ifelse(is.na(days), "Pending", ifelse(days > 0, "Late", "On time"))
}
```

```text
choices.R:1:11  status
  Cognitive complexity 3  (3 lines, depth 2)
  2 | ifelse(is.na(days), "Pending", ifelse(days > 0, "Late", "On time"))
    | ^^^^^^ +1  ifelse
    |                                ^^^^^^ +2  ifelse inside ifelse at 2:3  (1 + 1 for nesting)
```

The outer `ifelse()` adds 1. The inner call supplies the values
for non-missing days. It adds 2 because it sits in the outer call's
false result. Depth describes which result a reader is following.
[Base R can evaluate an entire branch vector](https://stat.ethz.ch/R-manual/R-devel/library/base/html/ifelse.html)
even when only some of its values are used.

`dplyr::if_else()` and `data.table::fifelse()` follow the same rule.
Their `missing` and `na` arguments count as results. The `ptype` and
`size` options of `if_else()` stay at the surrounding depth.
For these three functions, knalr recognises a uniquely abbreviated
test argument, such as `te =` for `test =` in `ifelse()`.

#### `case_when()`

You can scan a flat case table one row at a time. A decision inside
a result takes more work because you need to remember which row
selected it.

Listing the rows adds no points. Conditions keep their surrounding
depth. Results and the default sit one level deeper.

```r
status <- function(days) {
  dplyr::case_when(
    is.na(days) ~ "Pending",
    .default = ifelse(days > 0, "Late", "On time")
  )
}
```

```text
result.R:1:11  status
  Cognitive complexity 2  (6 lines, depth 2)
  4 | .default = ifelse(days > 0, "Late", "On time")
    |            ^^^^^^ +2  ifelse inside case_when at 2:10  (1 + 1 for nesting)
```

The only 2 points come from the `ifelse()` inside the default.
Putting the remaining test on its own row removes that nesting.

```r
status <- function(days) {
  dplyr::case_when(
    is.na(days) ~ "Pending",
    days > 0 ~ "Late",
    .default = "On time"
  )
}
```

```text
cases.R:1:11  status
  Cognitive complexity 0  (7 lines, depth 0)
```

Each row now gives a result directly, so the score drops to zero.
The first matching row still determines the result.

`--summary` groups observations by kind. Count
`case row`, `case is.na` and `case TRUE` together for the number of visible
conditions. The last two identify direct `is.na()` calls and literal
`TRUE`. A named fallback appears as `case default`. JSON links each site
to its table with `related_at`. Generated or spliced rows may be invisible.

The report notes a covered threshold when an earlier
simple numeric inequality on the same variable covers a later one, such as
`x > 10` before `x > 20`. Reversed comparisons such as `10 < x` work too.
After a literal `TRUE` condition, the report marks each later condition
in the same table as a `covered row`. These notes add no points.
`--explain` links the two locations. The check assumes ordinary numeric
comparisons and cannot infer overlap in arbitrary expressions.

The same scoring rules apply to `dplyr::replace_when()` and
`data.table::fcase()`. In `replace_when(x, a ~ y)`, the original
input `x` keeps its depth. In `fcase(a, x, b, y, default = z)`,
`a` and `b` are conditions. The results `x`, `y` and `z` sit one
level deeper.

A table adds 1 plus enclosing depth when its nearest enclosing
decision is a case table's result or default, or a result of
`ifelse()`, `if_else()` or `fifelse()`. For example,
`case_when(a ~ round(case_when(b ~ 1, .default = 0)))` scores 2.
The `round()` call leaves the nesting intact. Both
`ifelse(a, case_when(b ~ 1, !b ~ 0, .default = NA_real_), 0)` and
`ifelse(a, ifelse(b, 1, 0), 0)` score 3. A table in the test
of a vector choice stays at the surrounding depth.

The [rule weights](#rule-weights) `case-when`, `replace-when` and
`fcase` apply only when the table itself earns points. A flat table
stays free even if you increase its weight.

When rewriting a series of choices, check missing values, result
types and side effects. [dplyr evaluates all right-hand sides](https://dplyr.tidyverse.org/reference/case_when.html)
in `case_when()` and `replace_when()`, even when no row uses a result.

### Errors and warnings

To understand a call with an error handler, you have to follow
what happens on success and what happens on failure. Both paths
matter even when there's no explicit `if`.

Each named handler adds 1 plus enclosing depth to the caller.
The [weight key](#rule-weights) is `handler` for `tryCatch()` and
`rlang::try_fetch()`, or `calling-handler` for `withCallingHandlers()`.
An inline handler function gets a separate [callback score](#callbacks).

```r
read_cache <- function(path, strict = FALSE) {
  tryCatch(
    readRDS(path),
    error = function(e) {
      if (strict) stop(e)
      NULL
    }
  )
}
```

```text
handlers.R:1:15  read_cache
  Cognitive complexity 1  (9 lines, depth 1)
  4 | error = function(e) {
    | ^^^^^ +1  handler

handlers.R:4:13  error in read_cache (line 1)
  Cognitive complexity 1  (4 lines, depth 1)
  5 | if (strict) stop(e)
    | ^^ +1  if
```

On line 4, `error` adds 1 to `read_cache()`, which uses the `function`
limit. On line 5, `if (strict)` adds 1 to the inline handler, which
uses the `callback` limit. Raising the `handler` weight changes only
the first score.

The report labels handlers in `withCallingHandlers()` as
`calling handler` because execution can resume after they run.
Cleanup in `tryCatch(finally = ...)` runs either way, so only
decisions inside the cleanup add points.

Inside a loop, `tryCatch(read(x), error = recover, finally = clean())`
adds 2 for the error handler, even though `recover` is defined
elsewhere. The loop itself adds 1. A second named handler would add
another 2. Only `tryCatch()` treats `finally` as cleanup.

### Model formulas and survey designs

In a model formula, `||` can specify
[uncorrelated random effects](https://lme4.github.io/lme4/reference/lmer.html).
Counting it as a logical “or” would add points for a decision the
code never makes.

knalr ignores a parenthesised `||` term on the right of a two-sided
model formula when counting logical operators. It recognises this
syntax even outside a fitting call. Case table rows have their own
rules. Logical tests in `subset`
or inside calls such as `I()` still count.

```r
fit <- lme4::lmer(
  Reaction ~ Days + (Days || Subject),
  data = sleepstudy,
  subset = Days > 0 & (Days < 5 | Days == 9)
)
```

```text
model.R:1:1  <script>
  Cognitive complexity 2  (5 lines, depth 0)
  4 | subset = Days > 0 & (Days < 5 | Days == 9)
    |                   ^ +1  &
    |                               ^ +1  |
```

Both points come from mixing `&` and `|` in `subset`.
`(Days || Subject)` adds zero.

Survey formulas such as `~income` and `~region` in `survey::svyby()`
select variables. They add no points.

### Quoted R code and rlang

An expression can contain a decision without making it. Storing
an `if` as data leaves the choice for whoever evaluates it.

knalr skips the contents of `quote()`. It counts decisions when
the code passes the quoted expression directly to `eval()`.

```r
rule <- quote(if (include_tax) gross else net)
amount <- eval(quote(if (include_tax) gross else net))
```

```text
quoted.R:1:1  <script>
  Cognitive complexity 2  (2 lines, depth 1)
  2 | amount <- eval(quote(if (include_tax) gross else net))
    |                      ^^ +1  if
    |                                             ^^^^ +1  else
```

Line 1 adds no points. Line 2 adds 2 for `if` and `else`.
Replacing line 2 with `amount <- eval(rule)` would hide the choice
from knalr because it doesn't look up the value of `rule`.

knalr follows one layer of direct evaluation with `eval()`,
`eval.parent()`, `rlang::eval_bare()` or `rlang::eval_tidy()`.
It skips stored code in `expression()`, `alist()` and the expression
argument of `substitute()`. The environment argument of `substitute()`
still counts.

`bquote()` also stores code. An expression inside `.()` runs while
building the template, as does `..()` with literal `splice = TRUE`.
In `bquote(if (x) .(if (ready) 1 else 2))` only the second choice
counts, for 2 points. Wrapping it in `eval()` adds 1 for the outer
test. The injected choice keeps its original depth. Decisions in
`where` and `splice` are visited separately.

#### Injection with `!!` and `!!!`

Injection needs a value while R builds the expression. Any choice
needed to produce that value happens immediately.

In rlang's `expr()`, `quo()`, `exprs()` and `quos()`, knalr counts
decisions inside `!!` and `!!!`.
When an evaluator consumes `expr()` or `quo()` directly, injected
decisions still belong to the code building the expression. For example,
`eval_tidy(expr(if (a) !!(if (b) x else y)))` scores 3. The test of
`b` runs even when `a` is false, so it has no extra nesting cost.

```r
column <- function(use_gross) {
  rlang::expr(sum(!!(if (use_gross) rlang::sym("gross") else rlang::sym("net"))))
}
```

```text
injection.R:1:11  column
  Cognitive complexity 2  (3 lines, depth 1)
  2 | rlang::expr(sum(!!(if (use_gross) rlang::sym("gross") else rlang::sym("net"))))
    |                    ^^ +1  if
    |                                                       ^^^^ +1  else
```

The `if` and `else` choose the column while `column()` builds
the expression. They add 2 points even though the sum runs later.

## Where the points go

Calling a function in several places shouldn't multiply the points
for the decisions inside it. knalr counts them where the function
is defined.

Each unit starts at depth zero with its own score. Use the
[unit limits index](#unit-limits) to find its `[limits]` key in
`knalr.toml`. Limits only affect which scores get flagged.

### How knalr recognises calls

knalr reads the source without loading packages. It recognises
direct names such as `if_else()` and their expected namespaces such
as `dplyr::if_else()`. This also means a bare `expr()` can match
rlang's capture rule even without an import. Most special argument
positions use exact names first, then unnamed arguments in order.

A matching function parameter, including one in an enclosing function,
can hide a bare name. knalr also recognises direct function definitions
and assignments of `identity` earlier in the same block. For example,
after `quote <- function(x) x`, the expression `quote(if (ok) 1)`
adds 1. An explicit `base::quote(if (ok) 1)` still adds zero.

Top-level definitions can be a package's own API. knalr starts fresh
when entering a top-level function, so defining `observe()` earlier in
the file leaves the Shiny rule available inside that function.
Aliases, conditional assignments and package masking can give a call
a different meaning at runtime.

### Scripts and functions

The script can decide whether to call a function. The function
decides what to return when it runs.

knalr groups top-level decisions under `<script>`, which uses the
`script` limit. An ordinary function uses the `function` limit.
Calling it inside an `if` leaves its own nesting depth unchanged.
`--explain` and `--summary` include functions with zero points.
They also show zero-point scripts and chunks with observations,
data transformation branches or decisions disabled by a weight.

```r
sign_label <- function(x) {
  if (x < 0) "negative" else "non-negative"
}

if (interactive()) print(sign_label(-1))
```

```text
scope.R:1:1  <script>
  Cognitive complexity 1  (5 lines, depth 1)
  5 | if (interactive()) print(sign_label(-1))
    | ^^ +1  if

scope.R:1:15  sign_label
  Cognitive complexity 2  (3 lines, depth 1)
  2 | if (x < 0) "negative" else "non-negative"
    | ^^ +1  if
    |                       ^^^^ +1  else
```

Line 5 adds 1 to `<script>` for `if (interactive())`. The `if`
and `else` on line 2 add 2 to `sign_label()`.

The [error handler example](#errors-and-warnings) shows the same
boundary. Registering the handler adds a point to the caller.
The check inside the handler belongs to the handler's own score.

### Default arguments and nested functions

A default argument can decide what happens when a caller omits a
value. That decision belongs to the function that defines the default.

A nested function starts at depth zero. Its score includes choices
in its parameter defaults as well as its body.

```r
formatter <- function(prefix) {
  function(x, digits = if (is.integer(x)) 0 else 2) {
    paste0(prefix, formatC(x, format = "f", digits = digits))
  }
}
```

```text
defaults.R:1:14  formatter
  Cognitive complexity 0  (5 lines, depth 0)
defaults.R:2:3  <anonymous> in formatter (line 1)
  Cognitive complexity 2  (3 lines, depth 1)
  2 | function(x, digits = if (is.integer(x)) 0 else 2) {
    |                      ^^ +1  if
    |                                           ^^^^ +1  else
```

The default for `digits` adds 1 for `if` and 1 for `else` to the
inner function. `formatter()` itself scores zero.

### Callbacks

A callback is a function you pass to another function. In a list
operation, the callback decides what to do with each element.

knalr gives the callback its own score starting at depth zero.
This also applies to a formula in a recognised callback argument,
such as the second argument of `purrr::map()`.

The `callback` limit covers inline functions passed directly to a call,
even in a named argument. A function defined elsewhere keeps its `function`
limit. Functions returned through unshadowed `return()`, `invisible()`
and `identity()` also keep that limit. Functions stored in `list()` also use `function`, except for R6
members and callback lists in `across()`, `if_any()` and `if_all()`.

```r
with_lapply <- function(xs) {
  lapply(xs, \(x) if (length(x)) x[[1]] else NULL)
}

with_map <- function(xs) {
  purrr::map(xs, ~ if (length(.x)) .x[[1]] else NULL)
}
```

```text
callbacks.R:1:16  with_lapply
  Cognitive complexity 0  (3 lines, depth 0)
callbacks.R:2:14  lapply callback in with_lapply (line 1)
  Cognitive complexity 2  (1 line, depth 1)
  2 | lapply(xs, \(x) if (length(x)) x[[1]] else NULL)
    |                 ^^ +1  if
    |                                       ^^^^ +1  else

callbacks.R:5:13  with_map
  Cognitive complexity 0  (3 lines, depth 0)
callbacks.R:6:18  purrr::map callback in with_map (line 5)
  Cognitive complexity 2  (1 line, depth 1)
  6 | purrr::map(xs, ~ if (length(.x)) .x[[1]] else NULL)
    |                  ^^ +1  if
    |                                          ^^^^ +1  else
```

Both callbacks score 2 for `if` and `else`, regardless of the
length of `xs`. Both outer functions score zero.

#### Formula callbacks

A formula can describe a [model](#model-formulas-and-survey-designs)
or supply a function. knalr uses the argument position to decide
when a formula gets its own score.

For example, in `across(cols, ~ if (anyNA(.x)) 0 else mean(.x))`,
the formula runs on each selected column. Its score is 2. A decision
in the column selector `cols` stays in the surrounding function.

| Where a formula appears | When it gets a separate score |
| --- | --- |
| purrr | In recognised mapper, predicate and fallback arguments, including `map()`, `map_if()`, `walk()`, `map_depth()`, `modify_depth()`, `none()`, `reduce()`, `reduce2()`, `accumulate2()`, `keep()`, `discard()`, `safely()`, `possibly()` and `quietly()` |
| purrr variants | In `.f` of `modify2()`, `imodify()`, `modify_in()` and the data frame variants of `map()`, `imap()`, `map2()` and `pmap()` |
| purrr search | In `.f` of `detect()` and `detect_index()`, and `.p` of `head_while()` and `tail_while()` |
| stringr | In `replacement` of `str_replace()` and `str_replace_all()` |
| dplyr and tidyselect | In `.fns` of `across()`, `if_any()` and `if_all()`, including direct lists of formulas, `.f` of `group_map()`, `group_modify()` and `group_walk()`, `.fn` of `rename_with()` and `fn` of `where()` |
| ggplot2 | In the named `data` argument of `geom_*()`, `stat_*()` and `ggplot2::layer()`, or named `labels`, `breaks`, `minor_breaks` and `limits` of `scale_*()` |
| Function conversion | In `rlang::as_function()` and `purrr::as_mapper()` |

Parentheses around the formula keep its callback score. In an
unrecognised argument, a formula's decisions stay with the caller.
An explicit `function(x)` or `\(x)` always starts its own score when
knalr visits the definition.

### S3, S4, S7 and R6 methods

Several methods can share a generic name. To identify the right
implementation, knalr labels each method by its binding or registration.

Each method gets its own score. Registration adds no points.

| Definition | Example of a report label |
| --- | --- |
| S3 assignment | `describe3.record` |
| S4 registration | `setMethod("describe4", signature(x = "Record4"))` |
| S7 validator or method | `"Record7" validator` or `S7::method(describe7, Record7)` |
| R6 named member | `Account$add` or `Account$total` |

The [method examples](../tests/fixtures/methods.R) show how the first
three labels relate to the source. knalr also recognises S3 methods
registered with `registerS3method()`. Those use `method`, as do recognised
S4 and S7 registrations and named members in R6 `public`, `private` and
`active` lists. A literal R6 class name qualifies the member label. With a
dynamic or missing class name, only the member is shown. A plain assignment like `describe3.record <- function(...)`
uses `function` because a dot alone cannot establish S3 dispatch.

### Shiny

A Shiny app can update one output without running the others.
Separate scores tell you which output contains the decisions.

Each recognised render expression, reactive expression and observer
starts its own score at depth zero and uses the `shiny` limit.
The enclosing `server()` function below uses the `function` limit.

```r
server <- function(input, output, session) {
  output$title <- renderText({
    if (input$short) "Mean" else "Arithmetic mean"
  })
  output$value <- renderText({
    if (!length(input$x)) return("No data")
    mean(input$x)
  })
}
```

```text
app.R:1:11  server
  Cognitive complexity 0  (9 lines, depth 0)
app.R:2:19  output$title <renderText> in server (line 1)
  Cognitive complexity 2  (3 lines, depth 1)
  3 | if (input$short) "Mean" else "Arithmetic mean"
    | ^^ +1  if
    |                         ^^^^ +1  else

app.R:5:19  output$value <renderText> in server (line 1)
  Cognitive complexity 1  (4 lines, depth 1)
  6 | if (!length(input$x)) return("No data")
    | ^^ +1  if
```

The title scores 2 for `if` and `else`. The value scores 1 for its
empty-input check. Neither adds points to `server()`.

For `observeEvent()` and `eventReactive()`, knalr scores the handler
or value expression separately. The event expression stays with
the caller. In `observeEvent(if (live) input$go, if (ready) save())`,
the first test adds 1 to the caller at depth zero and the second
adds 1 to the observer.

[`req()`](https://shiny.posit.co/r/reference/shiny/latest/req.html)
can stop execution. The call costs zero, as do `validate()` and
`need()`. Decisions in their arguments still count. A low server
score leaves the interactions among outputs for you to review.

In `--summary`, knalr lists direct input reads, literal IDs in
`update*Input()` calls and accesses to locally assigned `reactiveVal()`
and `reactiveValues()` objects. It recognises both `vals$keep` and
`vals[["keep"]]`. JSON observations link reactive access sites to
the declaration with `related_at`. For input reads in an event expression,
`related_at` points to the registration. Reads in an explicit `isolate()`
or an [event handler or value expression](https://shiny.posit.co/r/reference/shiny/latest/observeevent.html)
are marked as isolated. The same applies to a recognised observer,
reactive expression or renderer wrapped directly or by pipe in
`bindEvent()`, including through `bindCache()`. The event inputs link to
the wrapped block. Cache keys and options such as `ignoreInit` stay separate.
An indexed replacement such as `vals$keep[1] <- FALSE` reads and writes
`vals$keep`. Using the field as an index, as in `rows[vals$keep] <- 0`,
only reads it.

When two or more units write the same value, `--explain` lists which
units write and read it. JSON includes their start positions in
`shared_state` on the declaring unit. Two writes in the same observer
count as one writer. Readers include isolated reads. These references
describe source locations and cannot predict which updates invalidate
an output. Aliases, dynamic IDs and conditional assignments can hide
relationships. All observations add zero points.

<details>
<summary>Recognised Shiny calls and widgets</summary>

knalr recognises `reactive()`, `observe()`, `observeEvent()` and
`eventReactive()`. It scores the expression in `renderUI()`,
`renderText()`, `renderPrint()`, `renderTable()`, `renderPlot()`,
`renderCachedPlot()`, `renderImage()` and `renderDataTable()` separately.
This also applies to DT's `renderDT()` and `renderDataTable()`,
`plotly::renderPlotly()` and `leaflet::renderLeaflet()`.
The report keeps the output name through direct and piped `bindCache()` and
`bindEvent()` calls. A literal named `quoted = TRUE`, `event.quoted = TRUE`,
`handler.quoted = TRUE` or `value.quoted = TRUE` allows one layer of direct
quotation in the corresponding argument. Dynamic flags cannot be resolved.

</details>

### testthat

The complexity of a test shouldn't depend on how many other tests
share its file.

Each `test_that()` body starts its own score at depth zero and uses
the `test` limit.

```r
test_that("finite values", {
  for (x in c(1, 2)) expect_equal(safe_log(x), log(x))
})

test_that("zero", {
  expect_true(is.na(safe_log(0)))
})
```

```text
tests.R:1:1  test_that("finite values")
  Cognitive complexity 1  (3 lines, depth 1)
  2 | for (x in c(1, 2)) expect_equal(safe_log(x), log(x))
    | ^^^ +1  for

tests.R:5:1  test_that("zero")
  Cognitive complexity 0  (3 lines, depth 0)
```

Only the first test has a loop. Calling
[`safe_log()`](#nested-conditions-and-early-returns) doesn't add
its score to either test.

The same separation applies to `describe()` and `it()` when the
description is a string literal or the body uses braces. Decisions
that generate test descriptions stay with the enclosing group.

### R Markdown and Quarto

A calculation and its display can share data while keeping their
decisions separate.

knalr scores each R chunk independently and keeps the original
document line numbers. The `chunk` limit applies to top-level code
in the chunk. A function defined there still uses the `function` limit.

````markdown
# Survey results

```{r}
#| label: estimate
estimate <- if (weighted) weighted.mean(x, weights) else mean(x)
```

```{r display}
if (show_result) print(estimate)
```
````

```text
survey.qmd:4:1  <chunk estimate>
  Cognitive complexity 2  (2 lines, depth 1)
  5 | estimate <- if (weighted) weighted.mean(x, weights) else mean(x)
    |             ^^ +1  if
    |                                                     ^^^^ +1  else

survey.qmd:9:1  <chunk display>
  Cognitive complexity 1  (1 line, depth 1)
  9 | if (show_result) print(estimate)
    | ^^ +1  if
```

The `display` chunk uses `estimate` but starts its own score on line 9.

knalr reads braced R fences, including `{r estimate}`. It skips
inline R and chunks marked `eval=FALSE` or `#| eval: false`. The literal `#| eval = FALSE` spelling also works.
Only top-level chunk options disable analysis. Container markup such as
`<details>` can immediately precede the fence.
Hidden setup chunks still count. A syntax error detected in a checked chunk or
a missing closing fence makes the check incomplete. knalr uses Air and
additional checks for native pipes, duplicate formals and string escapes.
Keep R's own parsing and package tests in CI. A successful scan does
not guarantee that R accepts every expression.

## Pipes and data transformations

A linear pipeline gives you one result to follow from step to step.
Adding a step needn't introduce a decision.

Neither `|>` nor `%>%` adds points or increases control flow depth.
Decisions inside a step follow the same rules as in a direct call.
knalr reports the shape of joins and binds separately from the score.

knalr also reports grouping changes, joins, direct
`DT[, column := value]` updates, `on.exit()` cleanup, Shiny validation,
explicit `return`, `next` and `break` sites, and inline versus referenced
condition handlers as observations. Use
`--summary` or read `observations` in JSON. A `grouped input` observation at a recognised
verb's closing parenthesis links back to the `group_by()` or `rowwise()`
call that supplied its grouping. In `x |> group_by(g) |> filter(ok) |> mutate(i = row_number())`,
both the filter and the row numbers use the groups defined by `g`.
The link continues through filters, `arrange()`, `select()`, `mutate()`,
`slice()` and its recognised helpers. A fresh `group_by()` with columns
starts a new link. Tracking stops at `ungroup()`, an empty `group_by()`,
named intermediates, summaries, joins and other unsupported steps.
These are syntactic hints. They cannot determine the table class or runtime grouping state. Each
handler keeps its existing registration cost. The observations add zero.

The `local grouping` observation marks `.by` in dplyr filters, mutations,
summaries, `reframe()` and `slice()`, `by` in the slice helpers and
named `by` or `keyby` in table subsets with a second argument. It does
not carry over to the next operation. For direct data.table updates,
`DT[, b := 2]` and ``DT[, `:=`(b = 2)]`` both report `DT[b]`.
Computed targets retain only the table name.
In `DT[, net := gross - fees, by = id][, rank := frank(net), by = id]`,
both updates and both grouping sites appear in the report. Tracking
stops at a subset without a direct update because it can return a new table.

```r
library(dplyr)

mean_by_group <- function(df) {
  df |>
    filter(is.finite(value)) |>
    group_by(group) |>
    summarise(avg = mean(value)) |>
    arrange(desc(avg))
}
```

```text
linear.R:3:18  mean_by_group
  Cognitive complexity 0  (7 lines, depth 0)
  The call ending at 7:32 uses grouping from 6:5.
```

Assigning each result to a variable would leave the score at zero.
Changing the first step to `filter(is.finite(value), active | invited)`
would add **2** for the
[mixed filter conditions](#row-filters-in-dplyr-and-datatable).

knalr matches piped inputs to arguments in recognised calls.
`x |> ifelse(yes, no)` and `ifelse(x, yes, no)` both score 1.
A direct `_` placeholder with `|>` or `.` with `%>%` can put the
input in a different argument.

### Aggregating after a join

A join can repeat a row when the second table has several matches.
Suppose two orders have amounts 5 and 7. The first has two tags and
the second has one. Summing after the join gives 17 instead of 12.

```r
order_total <- function(orders, tags) {
  orders |>
    dplyr::left_join(tags, by = "id") |>
    dplyr::summarise(total = sum(amount))
}
```

```text
total.R:1:16  order_total
  Cognitive complexity 0  (5 lines, depth 0)
  Check whether the join at 3:12 lets a row contribute more than once to the calculation at 4:12.
```

In JSON the `join aggregate` observation links the calculation at `at`
to the join at `related_at`. Each link adds zero points. knalr can't see
the input rows or determine whether the repetition is intentional.

The check recognises `left_join()`, `right_join()`, `full_join()`,
`inner_join()` and `cross_join()`. A literal `relationship` of
`"one-to-one"` or `"many-to-one"`, or `multiple` set to `"first"`,
`"last"` or `"any"`, suppresses the note for a matching join.
Filtering and nesting joins don't start a link.

The calculation must be `count()`, `add_count()`, or a `summarise()`
or `summarize()` with a direct `sum()`, `mean()` or `n()` expression.
The link follows the most recent qualifying join through filters,
selection, ordering, mutation, slicing, `group_by()` and `ungroup()`.
The [single-use assignment rule](#what-counts-as-a-prepared-table)
also applies. Other steps such as `distinct()` stop the link.

### Successive and nested joins

When a join prepares its second table inline, you have to follow
that preparation before returning to the main table.

knalr reports this work separately under
**Data transformations**. These measurements don't affect the
complexity score or CI.

- A join adds one **branch** when its second table (`y`) is a
  recognised transformation.
- **Depth** measures how many of those preparations nest inside
  one another.

```r
library(dplyr)

successive <- function(x, y, z) {
  x |>
    left_join(y |> filter(active), by = "id") |>
    left_join(z |> select(id, label), by = "id")
}

nested <- function(x, y, z) {
  x |> left_join(
    y |> filter(active) |> left_join(z |> select(id, label), by = "id"),
    by = "id"
  )
}
```

```text
joins.R:3:15  successive
  Cognitive complexity 0  (5 lines, depth 0)
  Data transformations  2 branches, depth 1
  The join at 5:5 uses a second table prepared at 5:20.
  The join at 6:5 uses a second table prepared at 6:20.
joins.R:9:11  nested
  Cognitive complexity 0  (6 lines, depth 0)
  Data transformations  2 branches, depth 2
  The join at 10:8 uses a second table prepared at 11:28.
  The join at 11:28 uses a second table prepared at 11:43.
```

In `successive()` both joins attach directly to `x`. In `nested()`
you need `z` to prepare `y`, so the second branch reaches depth 2.
The results can differ when a row of `x` matches `z` but has no
match in `y`.

The text report omits the extra line when the branch count is zero.

### Combining results

In `bind_rows()` and `bind_cols()`, the order of the inputs
shouldn't change how deeply their preparations nest.

knalr treats the deepest input as the main table and counts one
branch for each additional prepared table.

```r
library(dplyr)

count_rows <- function(x, y, z) {
  bind_rows(x = count(x), y = count(y), z = count(z), .id = "source")
}
```

```text
bind.R:3:15  count_rows
  Cognitive complexity 0  (3 lines, depth 0)
  Data transformations  2 branches, depth 1
```

Three independent counts feed `bind_rows()`. One supplies the
main table and the other two add a branch each at depth 1.

### What counts as a prepared table?

knalr can follow a table through a recognised dplyr call. It can't
infer what an arbitrary function returns.

| Expression | Branches | Reason |
| --- | ---: | --- |
| `left_join(x, y)` | 0 | Both inputs are existing tables. |
| `left_join(x, filter(y, active))` | 1 | The join prepares `y` with a filter. |
| `mutate(x, email = tolower(trimws(email)))` | 0 | The calls clean a column within one table. |
| `left_join(x, prepare(y))` | 0 | knalr can't tell what a custom helper returns. |

If `current <- filter(y, active)` immediately precedes
`left_join(x, current)`, knalr still counts one branch. It follows
simple `<-` and `=` assignments when the next statement contains the
only subsequent use of the name in that block. It doesn't trace
tables across functions.

<details>
<summary>Recognised dplyr calls</summary>

knalr accepts bare names and names prefixed with `dplyr::`.

| Operation | Functions |
| --- | --- |
| Join | `left_join`, `right_join`, `inner_join`, `full_join`, `semi_join`, `anti_join`, `nest_join`, `cross_join` |
| Bind | `bind_rows`, `bind_cols` |
| Choose or order rows | `filter`, `filter_out`, `distinct`, `arrange`, `slice`, `slice_min`, `slice_max`, `slice_head`, `slice_tail`, `slice_sample` |
| Change columns | `mutate`, `transmute`, `select`, `rename`, `rename_with` |
| Group or summarise | `group_by`, `ungroup`, `count`, `add_count`, `summarise`, `summarize`, `reframe` |

</details>

## How the scores compare with jarl

An early return can remove a level of nesting while adding an exit
path. That explains why the same edit can move the two scores in
opposite directions.

knalr gives more weight to nested decisions.
[jarl's cyclomatic complexity rule](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
estimates the number of paths through a function.

| Example above | knalr | jarl 0.7.1 |
| --- | ---: | ---: |
| [`safe_log()` with nested checks](#nested-conditions-and-early-returns) | 3 | 4 |
| `safe_log()` with early returns | 2 | 5 |
| [`separator()` with `else if`](#else-if-and-else) | 3 | 3 |
| [`separator()` with `switch()`](#switch) | 1 | 3 |
| [Shiny `server()`](#shiny) | 0 in `server()`, 2 and 1 in the outputs | 4 in `server()` |

The second `safe_log()` has one more explicit `return()`. jarl counts
that exit, while knalr counts one fewer level around the second test.
For `separator()` the alternatives stay the same. knalr gives the
single selector in `switch()` one point.

The table uses knalr 0.6.0 and
[jarl with its limit set to 1](research/jarl.toml).
