# R cognitive complexity

This page follows the development version on `main`. See the
[0.4.0 rules](https://github.com/lukakoning/knalr/blob/v0.4.0/docs/scoring.md)
for the current installers and GitHub Action.

The unit of review is one function. Each explicit closure starts at zero,
including `function(...)`, `\(...)`, callbacks and functions defined in
parameter defaults. Score a default expression in the function that declares
it. A nested function gets its own score even when created inside a loop.
Keep executable top-level expressions in a separate script region.

This R adaptation draws on [Campbell's cognitive complexity model](https://www.sonarsource.com/resources/cognitive-complexity/)
and [Complexipy](https://github.com/rohaquinlop/complexipy). Use the rules here
when comparing results across implementations.

| Construct | Points | Children |
| --- | ---: | --- |
| `if`, `for`, `while`, `repeat` | 1 + depth | Increase depth only in bodies. Conditions and loop sequences keep the surrounding depth. |
| Direct `else if` | 1 | Each arm has the depth of the first arm. |
| Final `else` | 1 | The arm has the depth of the first arm. |
| `switch()`, `ifelse()`, `dplyr::if_else()`, `data.table::fifelse()` | 1 + depth | Keep the selector at current depth. Nest the arms. |
| `case_when()`, `replace_when()`, `fcase()` | 0 for a flat table | Nest the results. A table inside a table result costs 1 + depth. |
| Named handler in `tryCatch()`, `rlang::try_fetch()` or `withCallingHandlers()` | 1 + depth | Skip `expr` and the cleanup argument `finally` of `tryCatch()`. Explicit functions get their own scores. |
| Direct recursion | 1 per function | Count the first call by the assigned name. |
| `&&`, `\|\|` | 1 per run | Count consecutive equal operators in source order in one connected logical expression, including parentheses. |
| `&`, `\|` | 1 per run if mixed | Count only expressions that combine both operators. A sequence of just one kind is free. |

Braces, comments, assignment, a plain function call, `return`, `stop`, `break`,
`next`, pipes and flat `case_when()` tables
add no points themselves. Walk expressions within them. A braced `else { if (...) ... }`
contains a nested decision. Only a direct `else if` continues a ladder.
Most call arguments start a new logical run. A lookup table with many literal
`switch` arms still has a single dispatch cost.

```r
accept <- function(a, b, c) {
  if (a) {                   # +1
    if (b) {                 # +2
      if (c) return(TRUE)    # +3
    }
  }
  FALSE
}
```

This scores 6. Three sequential early guards score 3. The expression
`a && b && c || d` scores 2. A mask such as `ok & !is.na(x)` scores zero.
`(a & b) | (c & d)` scores 3. Each `case_when()` row starts a fresh condition.
Short-circuit and vectorised runs are independent.

In dplyr, commas between conditions in `filter()`, `filter_out()` and
`when_all()` mean AND. In `when_any()` they mean OR. The report marks these
commas with `implicit &` or `implicit |` when both kinds occur in a mask.
For example, `filter(df, active, staff | invited)` and
`filter(df, active & (staff | invited))` both score 2. Data and named options
such as `.by` stay separate. An explicit `stats::filter()` is an ordinary call.

`lines` counts the physical lines from `function` or `\` to the end of the body,
including blanks, comments and inner functions. For `<script>` it covers the file.
`max_depth` counts the deepest stack of branches and loops in this region,
including dispatches and handlers. Logical runs and recursion add no levels.
Each contribution records its enclosing depth and nearest parent decision.
Neither lines nor depth creates a separate finding. At a limit
of 15 a score of 15 passes. The limit is a starting point for calibration.
The [pilot](research/README.md) measured alert volume, without validating
a universal threshold.

## R Markdown and Quarto

`knalr check` also finds `.Rmd` and `.qmd` files. Each fenced `{r}` chunk
starts a separate score. A function inside a chunk still gets its own
score. The report uses the document's line numbers. Git comparisons use
the chunk label when one is available. See the [survey example](checks.md#checking-a-quarto-report).

knalr reads [knitr chunk headers](https://yihui.org/knitr/options/) and
[Quarto cell options](https://quarto.org/docs/computations/execution-options.html)
for simple labels and explicit opt-outs. It skips `eval=FALSE` and
`#| eval: false`. Hidden setup chunks still count. Inline R, plain code
samples without braces and other languages are skipped. knalr never
renders the document, evaluates options or loads child documents.
An invalid R chunk or missing closing fence makes the check incomplete.

## How R calls are read

For direct calls with `|>` or `%>%`, match the pipe input as the first
positional argument unless a direct `_` or `.` placeholder supplies it
elsewhere. Match explicit argument names first. Count a piped expression
once. This covers simple argument placement, without simulating arbitrary
magrittr expressions.

Count the `na` argument of `fifelse()` as an alternative. Six nested `ifelse()` calls in successive alternatives score 21. A single
`ifelse()` scores 1. An `if` in the test adds a point at the current depth.
The `size` and `ptype` options of `if_else()` also keep the current depth.

For dplyr's `case_when()` and `replace_when()`, score each condition at
the surrounding depth and the result after `~` one level deeper. For
`data.table::fcase()`, read alternating conditions and results. A default
value is also a result. For example, `case_when(a ~ 1, b ~ 2)` scores zero,
while `case_when(a ~ if_else(b, 1, 2))` scores 2.

A `calling handler` can observe a warning or message and let execution
continue. It gets the same cost as a recovery handler. The report uses a
different label because a recovery suggestion may be inappropriate.

Skip quoted syntax in `quote()`, `expression()`, `alist()` and the expression
argument of `substitute()`. Inspect the environment argument of `substitute()`.
Treat `rlang::expr()`, `quo()`, `exprs()` and `quos()` as stored syntax.
Walk the operands of `!!` and `!!!` injections. A direct `eval()`, `eval.parent()`,
`rlang::eval_bare()` or `rlang::eval_tidy()` around a single capture restores
one layer of scoring. For example, `eval(quote(if (ok) x))` scores 1.
This syntax rule cannot follow a stored expression through a variable.

Each `testthat::test_that()` body starts a new score. Its description
identifies the test in reports and Git comparisons when it is a string
literal. Setup outside the test and computed descriptions stay in the
caller. The same rule applies to testthat's `describe()` and `it()` when
the description is a string or the body is a braced block. R6 methods
and explicit handler functions also start their own scores.

A one-sided formula supplied as a callback gets the same treatment as
`function(x)` or `\(x)`. This applies to

- dplyr's `across()`, `if_any()` and `if_all()`, including a direct
  `list()` of functions in `.fns`, plus [`group_map()`, `group_modify()` and
  `group_walk()`](https://dplyr.tidyverse.org/reference/group_map.html)
- purrr's map and walk families, `map_if()`, `map_at()`, `modify()`,
  `modify_if()`, `modify_at()`, `reduce()`, `accumulate()`, `keep()`,
  `discard()`, `detect()`, `some()`, `every()`, `safely()`, `possibly()`,
  `quietly()` and `as_mapper()`
- [`rlang::as_function()`](https://rlang.r-lib.org/reference/as_function.html)
- the named `data` argument of [ggplot2 layers](https://ggplot2.tidyverse.org/reference/geom_point.html)
  in `geom_*()`, `stat_*()` and `ggplot2::layer()`, and the named
  `labels`, `breaks`, `minor_breaks` and `limits` arguments of
  [`scale_*()`](https://ggplot2.tidyverse.org/reference/scale_continuous.html)

Ordinary model formulas and column selectors keep their context.

Give Shiny's deferred body its own score in `reactive()`, `observe()`,
`observeEvent()`, `eventReactive()`, `renderPlot()`, `renderCachedPlot()`,
`renderUI()`, `renderText()`, `renderPrint()`, `renderImage()`, `renderTable()`
and `renderDataTable()`. Use the same rule for `DT::renderDT()`,
`DT::renderDataTable()`, `plotly::renderPlotly()` and `leaflet::renderLeaflet()`.
Show an output name when it is written directly, as in `output$total` or
`output[["total"]]`, including a render call piped through
[`bindCache()` or `bindEvent()`](https://shiny.posit.co/r/reference/shiny/latest/bindevent.html).
The event expression and other options stay in the
caller. Report the Shiny call location and span. This measures each
body independently. Interactions between observers are outside the score.

Recognize direct names, including `base::` for base calls and the package names shown above.
A same-named parameter of the current function can mask a bare call. Named
arguments such as `error = function(e) ...` do not establish recursive bindings.
knalr reads syntax. It cannot reliably resolve aliases, other masked names,
mutual recursion or which arguments get evaluated at runtime.

## Models, surveys and data tables

[R model terms](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/formula.html)
such as `age * treatment` cost zero. In a two-sided model formula,
`(days || subject)` specifies [uncorrelated random effects](https://lme4.github.io/lme4/reference/lmer.html).
It gets the same score as `(1 | subject) + (0 + days | subject)`. An
actual test inside `if()` or `I()` still counts.

In [`survey::svyby(~income, ~region, design, svymean)`](https://rdrr.io/cran/survey/man/svyby.html),
the two formulas select variables. In `svyglm()`, a filter like
`subset = eligible & (working | retired)` scores 2.

In data.table, joins, `by`, `:=` and `.SD` add no points by themselves.
`DT[eligible & (working | retired), .N, by = region]` scores 2 for the
same filter. A function passed to `lapply(.SD, ...)` gets its own score.

## Methods and classes

Score the function implementing a method, including shorthand functions.
S3 assignments retain their binding, such as `print.record`. Direct
`registerS3method()` and S4 `setMethod()` calls include the generic and
signature in their labels. S7 `method(generic, class) <- function(...)`
retains the assignment target, including multi-dispatch lists. Validators,
constructors and property hooks defined as functions have separate scores.

These are syntax labels. The checker does not load classes, follow inheritance,
resolve dynamically registered implementations or run dispatch. The
[example definitions](../tests/fixtures/methods.R) exercise S3, S4 and S7.
