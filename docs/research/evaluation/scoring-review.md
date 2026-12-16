# Review of knalr’s cognitive complexity score

Reviewed 16 December 2026 at [4bad4ef](https://github.com/lukakoning/knalr/tree/4bad4ef). The changes proposed here are recommendations. All examples describe that revision unless marked as a trial.

**Keep the nesting penalty and separate callback scores. Fix cases where punctuation changes the score or its owner first.** The most useful improvement for everyday users is to show how the highlighted points add up to the total. Keep 15 as a configurable starting point while collecting evidence from R readers.

## What users can trust

All 88 tests passed. The [documentation tests](https://github.com/lukakoning/knalr/blob/4bad4ef/tests/docs.rs) reproduce the CLI output for all 25 R examples and the Quarto example in the [scoring guide](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md). The R examples also parsed with R 4.5.1. I reproduced all five jarl comparisons and both README scores with jarl 0.7.1 and the [research configuration](../jarl.toml).

Across 2,377 R files and 1,477 separate test files, the development build and the published 0.5.0 binary agreed on every previously reported score. The development build added one zero-point script with data transformations. Keeping that information separate works as intended.

The guides answer most questions about individual rules. They leave three practical questions open. Can a harmless rewrite change a finding? Where did the rest of the points come from? What does a low score rule out?

## Fix score changes caused by spelling

### 1. Parentheses can move an entire callback into its caller

[Formula recognition](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls/callbacks.rs#L202) checks the outermost syntax node. The extra parentheses on the second formula below make the mapper lose its score. Both functions return the same results for the integers from −5 through 109 with purrr 1.2.2.

```r
direct <- function(xs) {
  if (length(xs)) {
    purrr::map(xs, ~ if (.x > 0) if (.x < 100) if (.x %% 2 == 0) if (.x > 8) if (.x != 22) .x)
  }
}

parens <- function(xs) {
  if (length(xs)) {
    purrr::map(xs, (~ if (.x > 0) if (.x < 100) if (.x %% 2 == 0) if (.x > 8) if (.x != 22) .x))
  }
}
```

The first caller scores **1** and its callback scores **15**. Both pass. The second caller scores **21** and fails an enforced check at 15. All five tests inherited one extra level and the caller absorbed the whole cost.

The [case table walker](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls/tables.rs#L48) has the same problem. `case_when(a ~ ifelse(b, 1, 0), .default = 0)` scores 2. Wrapping the whole row in parentheses gives 1. With `a ~ (b || c)`, the score goes from 1 to 0 because the row falls through to the model-formula exception.

Unwrap redundant parentheses before recognizing formula arguments, formula lists and case rows. Preserve the original call and argument for labels and Git matching. Test the owner, depth, points and limit result, including a named argument and an unrelated model formula.

### 2. A piped predicate loses the implicit logical operator

| Equivalent expressions in dplyr 1.2.1 | Direct | Piped |
| --- | ---: | ---: |
| `when_all(a, b \| c)` and `a \|> when_all(b \| c)` | 2 | 0 |
| `when_any(a & b, c)` and `(a & b) \|> when_any(c)` | 2 | 0 |

[Mask scoring](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls/masks.rs#L44) looks for a comma before the next predicate. The first explicit argument follows an opening parenthesis when a pipe supplies the first predicate. The lost separator leaves a single kind of vector operator, so both points disappear.

Use the pipe token to locate the implied operator when no comma exists. Test both pipes, more than two predicates, nested masks and options. Keep the data input of `filter()` outside the predicate group.

### 3. Bare names can hide real decisions or invent recursion

[Call classification](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls.rs#L88) checks the current function’s parameters. A preceding local binding can change the meaning of the call just as completely.

```r
f <- function(x) {
  quote <- function(value) value
  quote(if (x) 1 else 2)
}

g <- function(n) {
  g <- identity
  g(n)
}
```

The first caller scores **0** even though the choice is evaluated. The second scores **1** for recursion even though it calls a local helper. An outer parameter named `quote` is also forgotten when entering a nested function.

Handle clearly established local functions and enclosing parameters first. Preserve explicit namespace calls. A variable with a matching name can hold a non-function, so suppressing every special case after any assignment would introduce new errors. Document the uncertainty around aliases, conditional rebinding, package masking and dynamic calls.

### 4. Match arguments according to the particular R call

- [The conditional walker](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls.rs#L137) treats a result named `EXPR` as the selector. `switch("EXPR", EXPR = if (a) 1 else 2)` scores 3. Renaming both occurrences to `"test"` and `test` gives 4. [R always uses the first argument of switch](https://stat.ethz.ch/R-manual/R-devel/library/base/html/switch.html). Both should score 4.
- [Argument matching](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls.rs#L245) handles exact names and positional arguments. `ifelse(test = if (a) TRUE else FALSE, yes = 1, no = 2)` scores 3. Using `te =` gives 4. Document the limitation now. Support [partial matching](https://stat.ethz.ch/R-manual/R-patched/doc/manual/R-lang.html#Argument-matching) only with complete, unambiguous formals for that function.

## Which rules are worth changing?

### Changes I would make

**Preserve mixed vector logic through negation.** `a & (b | c)` scores 2 and `a & !(b | c)` scores 0. The second expression still requires grouping the alternatives and reversing the answer. The same gap occurs with `filter(df, a, !(b | c))`. The [walker](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score.rs#L242) preserves the group through parentheses and resets it at unary `!`. Carry the vector group through logical negation. Give the negation itself zero points. Keep function calls like `any()` as boundaries and test tidy injection separately. This changed one package function in the trial, survival’s `tmerge()`, from 385 to 387.

**Count explicit recursion through [`Recall()`](https://stat.ethz.ch/R-manual/R-devel/library/base/html/Recall.html).** A function that calls itself by name scores one more than the same function using `Recall()`. Eight direct uses occur in five functions in MASS, ggplot2 and lme4. Reuse the once-per-function rule, including when both spellings occur. Check anonymous closures, shadowing and quoted calls. Avoid guessing indirect cycles.

**Treat a lone braced alternative consistently with an `else if` chain.** The [current test](https://github.com/lukakoning/knalr/blob/4bad4ef/tests/scoring.rs#L60) deliberately gives the following forms 5 and 8.

```r
while (x) if (a) b else if (c) d else e
while (x) if (a) b else { if (c) d else e }
```

The second spelling currently costs an extra `else` and a deeper `if`. I would score both 5 when the entire alternative is a single `if`, allowing braces, parentheses and comments. Keep the existing nesting cost for `else { prepare(); if (c) d }`. This is a policy change. Check the six findings it removes before release, particularly stringr’s `fix_replacement_one()`, where the two blocks distinguish escape states.

### Changes I would test with readers first

**Nested vector choices.** For all four combinations of non-missing logical inputs, these five functions of `a` and `b` produced the same numeric values in R. They differ in how many choices a reader must track.

| Expression | Current score |
| --- | ---: |
| `case_when(a & b ~ 1, .default = 0)` | 0 |
| `ifelse(a, case_when(b ~ 1, .default = 0), 0)` | 1 |
| `case_when(a ~ ifelse(b, 1, 0), .default = 0)` | 2 |
| `case_when(a ~ case_when(b ~ 1, .default = 0), .default = 0)` | 2 |
| `ifelse(a, ifelse(b, 1, 0), 0)` | 3 |

The first expression removes a decision level. The next four all require tracking two choices. The [special case for nested tables](https://github.com/lukakoning/knalr/blob/4bad4ef/src/score/calls/tables.rs#L19) only charges a table when the nearest enclosing decision is another case table. Try a consistent rule where the outer flat table stays free and any table within a vector choice’s result pays the same nesting charge as a table within another table. Compare the middle rows before adopting it.

For long flat tables, first report the number of ordered conditions separately. A list of equality lookups and a list of overlapping eligibility rules can both score zero. Charging every row would penalize straightforward lookups. The package sample contains too few uses to calibrate this rule.

**Repeated error handlers.** Keep recovery handlers and their separate bodies. Try one registration cost per `withCallingHandlers()` call alongside a visible count of handlers. This would move testthat’s `test_code()` from 17 to 10. Several handlers are simple references, but others change state or invoke restarts. A blanket discount could hide distinctions the reader needs to track.

### What I would keep

- Keep the nesting premium. Removing it would drop 167 of 504 findings. Keep `return()`, `next`, `break` and `stop()` free. Charging exits would discourage useful guards.
- Keep the fixed cost of alternatives, the single selector cost for `switch()`, and logical runs. Removing all final `else` charges would drop 83 findings. Removing logical charges would drop 51. The alert counts measure how consequential these choices are.
- Keep simple [`%||%` defaults](https://www.stat.ethz.ch/R-manual/R-devel/library/base/html/Control.html) free. In a trial, ggplot2’s `draw_key_label()` rose from 2 to 18 primarily for independent display defaults.
- Keep callbacks, Shiny blocks and tests separate. A zero in `server()` says little about interactions among outputs. Consider showing the number of child scores and the highest one in an expanded report. Keep them out of the parent total. For [Shiny guards](https://shiny.posit.co/r/reference/shiny/latest/req.html), explain that `req()` can stop execution even though registering a requirement costs zero.
- Keep line count and data transformation branches descriptive. A linear pipe or a long list of settings need not imply interacting decisions.

## Make the score easier to audit

### Show the missing points in the default report

In **484 of 504** package findings the three highlights accounted for less than half of the total. The median share was **26%**. The [text report](https://github.com/lukakoning/knalr/blob/4bad4ef/src/output.rs#L162) counts the remaining contributions. Users still have to rerun the tool to find their point value.

For the [README example](https://github.com/lukakoning/knalr/blob/4bad4ef/README.md#example), the displayed charges are 3, 4 and 4. The last line could account for the missing 5 points.

```text
  … 4 more contributions add 5 points (use --explain)
```

I would also show the full arithmetic next to the rewrite in the README.

> The loop adds 1 point. The four checks add 2, 3, 4 and 4. Each of the two `else` branches adds 1, bringing the total to 16. After the rewrite, each check sits directly in the loop. The loop and four checks now cost 1 + 4 × 2 = 9. Shallower nesting saves five points. Removing the two `else` branches saves another two.

For a finding, show a compact breakdown such as **16 points = 7 contributions + 9 nesting points**. Today each contribution starts at 1, so the nesting premium is `score - contribution_count`. This also distinguishes a long list of checks from a few deeply nested ones. In expanded output show `+4 if (1 + 3 enclosing levels)` or `+1 else (fixed)` alongside the existing parent location.

### Make the Git label describe the change accurately

In a temporary Git repository, I started with five nested checks worth 15. I wrapped only the deepest check in `if (ready)`. The score rose to 21. The new guard costs 5 and the existing check goes from 5 to 6. The CLI marked the existing check `+6 [new]`.

[Git matching](https://github.com/lukakoning/knalr/blob/4bad4ef/src/compare.rs#L320) compares the kind and full cost of contributions. [The Action](https://github.com/lukakoning/knalr/blob/4bad4ef/.github/review.py#L80) uses that same highlight. Use “largest unmatched contribution” when identity is uncertain. When an unchanged expression can be matched confidently, show its previous and current costs and label the new guard separately. A contribution’s full cost and the change in that cost answer different questions.

### Avoid recommending a change the code already makes

Of 59 findings with the [loop tip](https://github.com/lukakoning/knalr/blob/4bad4ef/src/output.rs#L71), at least four already used `next` at the selected check. Examples include Shiny’s `dataTablesJSON()` at `R/utils.R:612` and tidyr’s `str_separate_wider_regex()` at `R/separate-wider.R:493`. Other tips pointed at `break` or an `if` producing an assigned value. Suppress this tip for exits and value expressions. Prefer a positive example where inverting the guard can actually flatten a nested body.

### Add one example combining the rules

The guide works well as a reference. A short example near the top can teach readers how to calculate a total without reading every section.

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

| Contribution | Enclosing levels | Points |
| --- | ---: | ---: |
| `for` | 0 | 1 |
| First `if` | 1 | 2 |
| `&&` in the test | 1 | 1 fixed |
| `else if` | 1 | 1 fixed |
| `if (strict)` | 2 | 3 |
| Final `else` | 1 | 1 fixed |
| **Total** | **Maximum reported depth 3** | **9** |

The first test is inside the loop, so the report puts `&&` inside the `for`. Each alternative’s body adds one level, even when the alternative itself costs a fixed point. The function calls, including `stop()`, are free.

### Fill the remaining gaps in the guide

| Section | Clarification to add |
| --- | --- |
| [Depth](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#what-adds-points) | A contribution’s `depth` counts enclosing levels. Reported `max_depth` is the maximum of `depth + 1` for charged structural decisions, or zero if none. Logical runs and recursion never update it. A flat case result can have a logical point at depth 1 while the header shows depth 0. |
| [Logical runs](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#logical-operators) | Show where a run ends. Parentheses preserve a run. Calls, negation and switching between scalar and vector families currently separate groups. Recognised mask helpers can connect groups. |
| [Models](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#model-formulas-and-survey-designs) | Describe the parenthesised `\|\|` exception as a syntax heuristic. The checker can apply it outside model fitting, and expressions inside `I()` still count. |
| [Quoted code](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#quoted-r-code-and-rlang) | Keep the distinction between stored code, immediate evaluation and injection. State explicitly that a bare name such as `expr` can match even without an import. |
| [Vector choices](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#vectorised-choices) | Explain that depth describes which result a reader is interpreting. It does not predict which expressions execute. [dplyr evaluates all case results](https://dplyr.tidyverse.org/reference/case_when.html), and [base ifelse](https://stat.ethz.ch/R-manual/R-devel/library/base/html/ifelse.html) can evaluate a whole branch vector. Include evaluation, missing values and types in rewrite advice. |
| [Case tables](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#case_when) | Explain that a wrapper such as `round()` does not reset nesting. Show the alternating pairs and `default` in `fcase()`, the unchanged input in `replace_when()`, and the point for a nested table in the index. |
| [Handlers](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#errors-and-warnings) | Include a named reference, a handler inside a loop and a `finally` block. Registration costs points even when the body is defined elsewhere. Only `tryCatch()` treats `finally` specially. |
| [Function boundaries](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#where-the-points-go) | Describe direct name matching and shadowing limits once. List supported formula slots, including `safely()`, `possibly()` and `quietly()`. An ordinary function literal gets a score even in an unknown call. Unknown formulas can leave decisions in the caller. |
| [Shiny](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#shiny) and [testthat](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#testthat) | Show one event expression or computed test description with a decision. Its points belong to the caller, while the handler or test body starts at zero. Qualify “each Shiny output” in the [README](https://github.com/lukakoning/knalr/blob/4bad4ef/README.md#how-does-knalr-relate-to-jarl) with “recognised”. |
| [Scripts and chunks](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/scoring.md#scripts-and-functions) | `--explain` includes zero-point functions. A script or chunk with neither contributions nor transformation branches has no separate row. Physical line spans include nested functions even when their points belong elsewhere. |
| [Limit](https://github.com/lukakoning/knalr/blob/4bad4ef/docs/setup.md#project-settings) | 15 passes and 16 is flagged. Git gates new or increased scores above the limit. A low score can still hide state changes, interactions between callbacks or order-dependent business rules. |

## Evidence and limits

I used the [pinned 30-package sample](packages.csv) and [existing sampling method](reproduce.md). Package results below exclude scripts, tests, examples and vignettes. I checked the sum of all contributions in each full report. The main sample contains **20,689 functions and callbacks**, of which **504 (2.44%)** exceed 15. The corresponding counts above 12 and 18 are 682 and 393.

Each trial changed one rule in isolation. For the new rules I used a separate build, checked its unmodified scores against the development binary and matched regions by file, line and column. For removal trials I recomputed totals from full JSON contributions.

| Trial | Package scores changed | Effect on findings above 15 |
| --- | ---: | ---: |
| Treat a lone wrapped `if` after `else` as a continuation | 133 | −6 |
| Keep vector groups across unary `!` | 1 | 0 |
| Add one point per contiguous `%||%` chain | 724 | +17 |
| Add one point per bare or Shiny `req()` or `validate()` call | 10 | 0 |
| Add one point per recognised case table | 4 | 0 |
| Charge only the first calling handler per call | 14 | −1 |
| Give every contribution exactly one point | 2,195 | −167 |
| Remove all final `else` points | 3,589 | −83 |
| Remove logical runs | 2,487 | −51 |

All 504 package findings contained an `if`. Only four package functions changed in the case-table trial, compared with 52 regions in the separate test files. The package sample gives much stronger evidence about conventional control flow than about analysis scripts.

The [30 earlier review notes](review.csv) matched the scores at the reviewed revision. Fourteen of 17 examples marked “review” exceeded 15. One of six marked “leave” did too. Seven were mixed. These are selected examples from one AI reviewer. They cannot establish accuracy. For instance, survival’s `print.survcheck()` scores 18 partly because five independent sections choose singular or plural labels. A Shiny callback at `R/shiny.R:1257` has four levels of nesting and passes at exactly 15.

[Muñoz Barón and colleagues](https://arxiv.org/abs/2007.12520) found associations with comprehension time and perceived difficulty, with mixed results for correctness. [Lavazza and colleagues](https://doi.org/10.1016/j.jss.2022.111561) found limited advantage over simpler measures. Neither study validates knalr’s weights or the cutoff for R.

**Next validation step.** Sample cases where the trials and current checker disagree, plus low-scoring analysis scripts, Shiny apps and ordinary controls. Ask independent R readers, blind to the scores, to predict an output or trace an error path. Record correctness, time and perceived difficulty separately. Compare the current and proposed rules against line count and cyclomatic complexity at the same alert volume on held-out projects. Keep punctuation and attribution checks as deterministic regression tests.
