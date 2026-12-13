# R cognitive complexity v1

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
| Direct `switch(x, ...)` | 1 + depth | Keep the selector at current depth. Nest the arms. |
| `&&`, `\|\|` | 1 per run | Count consecutive equal operators in source order in one connected logical expression, including parentheses. |

Braces, comments, assignment, a plain function call, `return`, `stop`, `break`,
`next`, pipes, recursion, vectorised operators and vectorised conditional calls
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
`a && b && c || d` scores 2. A straight-line wrapper can score 0 even if
the caller would be easier to understand without it. Report potential
forwarding independently.

Expose the syntax location, kind and added points of every charge. At a limit
of 15 a score of 15 passes. The limit is a starting point for calibration.
The [pilot](research/README.md) measured alert volume, without validating
a universal threshold.

## Cases to refine before a stable release

Distinguish quoted expressions, formulas and calls that capture code from
ordinary execution. Resolve aliases, shadowed names, namespace-qualified calls,
methods and implicit Shiny callbacks conservatively. A syntax-only score cannot
determine runtime dispatch or evaluation. Version any change that alters the
meaning of existing scores.
