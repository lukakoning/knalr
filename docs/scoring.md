# R cognitive complexity v3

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
| Named `tryCatch()` handler | 1 + depth | `expr` and `finally` add no handler cost. Explicit callbacks get their own scores. |
| Direct recursion | 1 per function | Count the first call by the assigned name. |
| `&&`, `\|\|` | 1 per run | Count consecutive equal operators in source order in one connected logical expression, including parentheses. |
| `&`, `\|` | 1 per run if mixed | Count only expressions that combine both operators. A sequence of just one kind is free. |

Braces, comments, assignment, a plain function call, `return`, `stop`, `break`,
`next`, pipes and flat `case_when()` tables
add no points themselves. Walk expressions within them. A braced `else { if (...) ... }`
contains a nested decision. Only a direct `else if` continues a ladder.
A call argument starts a new logical run. A lookup table with many literal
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
`(a & b) | (c & d)` scores 3. Count runs separately in each filter or
`case_when()` argument. Short-circuit and vectorised runs are independent.

`lines` counts the physical lines from `function` or `\` to the end of the body,
including blanks, comments and inner functions. For `<script>` it covers the file.
`max_depth` counts the deepest stack of branches and loops in this region,
including dispatches and handlers. Logical runs and recursion add no levels.
Each contribution records its enclosing depth and nearest parent decision.
Neither lines nor depth creates a separate finding. At a limit
of 15 a score of 15 passes. The limit is a starting point for calibration.
The [pilot](research/README.md) measured alert volume, without validating
a universal threshold.

## How R calls are read

For direct calls with `|>` or `%>%`, match the pipe input as the first
positional argument unless a direct `_` or `.` placeholder supplies it
elsewhere. Match explicit argument names first. Count a piped expression
once. This covers simple argument placement, without simulating arbitrary
magrittr expressions.

Count the `na` argument of `fifelse()` as an alternative. Six nested `ifelse()` calls in successive alternatives score 21. A single
`ifelse()` scores 1. An `if` in the test adds a point at the current depth.
The `size` and `ptype` options of `if_else()` also keep the current depth.

Skip quoted syntax in `quote()`, `expression()`, `alist()` and the expression
argument of `substitute()`. Inspect the environment argument of `substitute()`.
Treat `rlang::expr()`, `quo()`, `exprs()` and `quos()` as stored syntax.
Walk the operands of `!!` and `!!!` injections. A direct `eval()`, `eval.parent()`,
`rlang::eval_bare()` or `rlang::eval_tidy()` around a single capture restores
one layer of scoring. For example, `eval(quote(if (ok) x))` scores 1.
This syntax rule cannot follow a stored expression through a variable.

Explicit handler functions and R6 methods start their own scores.

A one-sided formula supplied as `.f` to a known purrr mapper starts a
separate score. This includes `map()`, `map2()`, `imap()`, `pmap()`, their
typed variants and the corresponding walk functions. Ordinary model
formulas keep their context.

Give Shiny's deferred body its own score in `reactive()`, `observe()`,
`observeEvent()`, `eventReactive()`, `renderPlot()`, `renderCachedPlot()`,
`renderUI()`, `renderText()`, `renderPrint()`, `renderImage()`, `renderTable()`
and `renderDataTable()`. The event expression and other options stay in
the caller. Report the Shiny call location and span. This measures each
body independently. Interactions between observers are outside the score.

Recognize direct names, including `base::` for base calls and the package names shown above.
A same-named parameter of the current function can mask a bare call. Named
arguments such as `error = function(e) ...` do not establish recursive bindings.
knalr reads syntax. It cannot reliably resolve aliases, other masked names,
mutual recursion or which arguments get evaluated at runtime.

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
