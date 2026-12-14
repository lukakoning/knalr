# Does knalr flag the right R code?

**Update for knalr 0.4.0.** The [latest comparison](v4.md) includes 1,477
test files and a review of every finding that crossed the default limit.

**Update for knalr 0.3.0.** We reran the [same sources and probes](recheck.md)
after changing the scoring rules. The pipe and `fifelse()` discrepancies
reported below are fixed. The rest of this page records the 0.2.0 baseline.

**Original recommendation** · Keep 15 as an advisory starting point. Fix two scoring inconsistencies before
asking agents to enforce it. A native pipe can turn a passing function into a
finding when removed. Six nested choices cost 21 with `ifelse()` and zero with
`data.table::fifelse()`. Both differences give agents a way to lower a score
while leaving the decisions intact.

[Explore six limits by package](explore.html) · [30 code reviews](review.csv) ·
[40 R probes](patterns.csv) · [Reproduce the study](reproduce.md)

Open the HTML file locally to change the limit. The tables below summarize
the December 2026 run of knalr 0.2.0. All numbers use **strictly above** the limit.

## What was measured

We parsed 2,377 R files from [30 pinned CRAN releases](packages.csv).
The bulk of the sample is package implementation code. We kept Shiny examples
and vignette scripts separate to see how knalr treats user-facing R code.

| Source | R files | Functions | Functions above 15 | Scripts above 15 |
| --- | ---: | ---: | ---: | ---: |
| Package `R/` directories | 2,145 | 20,533 | 500 | 0 |
| Bundled Shiny examples and helpers | 130 | 206 | 1 | 1 |
| Vignette R scripts | 102 | 332 | 0 | 2 |

Callbacks count separately. A script score covers top-level decisions across a
whole file. Both flagged vignette scripts came from survival, where a single
document can contain many separate examples. The package numbers below are
whole-tree counts. A pull request would only flag new or increased scores.

## Where the limit matters

| Limit | Functions flagged | Files affected | Review / mixed / leave in the 30 inspected |
| ---: | ---: | ---: | ---: |
| 10 | 837 | 526 | 17 / 5 / 4 |
| 12 | 680 | 446 | 17 / 5 / 2 |
| **15** | **500** | **356** | **14 / 3 / 1** |
| 18 | 391 | 285 | 11 / 3 / 0 |
| 20 | 359 | 265 | 11 / 1 / 0 |
| 25 | 270 | 207 | 6 / 1 / 0 |

At 15, **2.44%** of package functions triggered a finding. The rate ranged
from zero in promises and shinyvalidate to 12 of 59 functions in rpart.
Just two packages, survival and data.table, contributed 189 of the 500.
Ten findings were in files named like copied helpers (`import-standalone-*`
or `staticimports.R`). Check where those files are maintained before editing.
[See all 30 packages](by_package.csv).

For the [source review](review.csv), one AI reviewer inspected six functions
from each of five score ranges. Scores were hidden in the first-pass excerpts.
The judgment was whether the control flow warranted a closer look. Of the 18
findings above 15, **14 warranted review**, three were mixed and one was easy
to follow. Three of the 12 passing functions also warranted review.

Lowering the limit to 12 caught all three in this sample and added **180**
findings across the packages. Raising it to 20 lost three more review-worthy
cases. This small, deliberately balanced sample cannot estimate precision,
recall or a universal threshold. Get independent R reviewers to judge a larger
sample, especially around scores 12–20, before changing the default.

## Findings worth reading

These locations refer to the exact releases in the manifest.

| Where | Score | What the source showed |
| --- | ---: | --- |
| `dbplyr/R/tidyeval.R:206`, `partial_eval_call` | 31 | Rewriting a call can change which expressions run locally. Follow how pronouns, local evaluation and the fallback interact. |
| `recipes/R/dummy.R:368`, `bake.step_dummy` | 18 | A contrast choice can change sparse mode inside a loop. Check the effect on the next column too. |
| `survival/R/print.survcheck.R:1` | 18 | Five independent print sections each pick singular or plural wording. The repetition is easy to scan. An agent should be able to leave this alone. |
| `shiny/R/shiny.R:1257`, bookmark callback | 15 | Directory creation sits under several checks. The callback also transfers saved values. Its enclosing `makeScope` at line 1111 scores zero. |
| `shiny/R/test-server.R:65`, `testServer` | 13 | Testing a module and testing an app involve different environments and cleanup. The individual checks are mostly flat. |
| `usethis/R/git-default-branch.R:399` | 13 | Local and fork rename paths reappear in reporting. A reader must track which side effects happened. |

The low scores illustrate a boundary of this metric. State changing over
time, evaluation environments and side effects can be hard to follow even
with little nesting.

## Does knalr add anything beyond existing measures?

We selected the **same number of functions** with each measure. A score of
15 has different meanings across tools.

| Other ranking | Also in knalr’s top 500 | Range across tied scores |
| --- | ---: | ---: |
| Jarl cyclomatic complexity | 394 | 391–400 |
| cyclocomp | 369 | 365–374 |
| Maximum decision depth | 338 | 320–348 |
| Physical lines | 293 | 293–294 |

The [overlap table](overlap.csv) includes the cutoffs. The tools agree often.
They also make different choices. In the probes, six nested checks scored
21 in knalr and 7 in Jarl. Six equivalent early guards scored 6 and 13.
Both versions returned the same values for all 64 nonmissing logical input
combinations. Jarl also scores each arm of a flat dispatch. knalr scores
the dispatch once.

Length alone would miss short tangles. **48 findings** spanned 40 lines or
fewer, while **83 passing functions** spanned 100 or more. Physical lines
include inner functions, comments and blanks. Keep length and depth visible
as context. Overlap alone cannot tell us which ranking people prefer.

## R patterns that deserve different treatment

### 1. Fix pipes and vectorized calls first

These functions come from the [paired probes](patterns.R#L151). Their
return values matched in [216 combinations](verify.R) with missing values
allowed in the vectorized tests.

```r
direct <- function(x, y, z, active, ready, valid) {
  if (active && ready) {
    if (valid) ifelse(x, ifelse(y, ifelse(z, 1, 0), 0), 0)
  }
}

piped <- function(x, y, z, active, ready, valid) {
  if (active && ready) {
    if (valid) x |> ifelse(ifelse(y, ifelse(z, 1, 0), 0), 0)
  }
}
```

With the same function name in a temporary Git repository, changing piped
to direct produced **14 → 16** and exit 1 with `--fail`. knalr reads the
first visible argument of the piped call as the test. R supplies `x` as
the test, so that visible argument is an arm. Fix argument matching for
native pipes and add tests for named arguments and placeholders. Check
magrittr separately because its placeholder rules differ.

Six nested calls to base `ifelse()` and `dplyr::if_else()` each scored 21,
including inside `mutate()`. The `data.table::fifelse()` version scored 0.
The three outputs agreed on a numeric vector of 12 elements including
`NA`. Add recognition of direct `data.table::fifelse()` calls. Similar
outputs in this fixture do not imply interchangeable type or evaluation rules.

### 2. Be precise about callbacks and Shiny

A callback with six nested checks scored 21 even when its parent scored
zero. This is desirable. In package sources, 19 of 3,658 nested functions
exceeded 15. The other probes show how the choice of callback syntax affects the score.

| Pattern | Enclosing score | Separate scores |
| --- | ---: | --- |
| `purrr::map()` with `function(x)` or `\(x)` under a guard | 1 | 6 |
| Same map using a formula | 10 | none |
| Three separate `observeEvent()` expressions | 18 | none |
| Three explicit callbacks with the same decision bodies | 0 | 6, 6, 6 |
| `moduleServer()` with a deeply nested render expression | 0 | 21 |
| R6 class factory with two methods | 0 | 6, 6 |
| `tryCatch()` with an explicit error function | 7 | 6 |

The map variants agreed on the probe inputs. A formula is scored inside
the parent, including its enclosing guard. Independent Shiny observers
also accumulate into one server score. In bslib’s `build-a-box` example,
`server_value_box` at `R/mod-value-box-ui.R:128` scored 17 at depth 2.
In the toolbar example, a 496-line server at `app.R:376` scored 15.
Both distribute work across many reactive expressions.

Test separate attribution for known callback arguments before adopting it.
Splitting every expression could hide a server with many interacting parts.
Keep model formulas and ordinary tilde expressions out of that experiment.

### 3. Preserve cheap tables, acknowledge what zero misses

The dplyr recoding vignette uses clear ordered categories and simple label
mappings. The flat `case_when()` probe scores zero, as does a harder example
with overlapping conditions and missing values. Alternating `&&` and `||`
scores 5. Alternating vectorized `&` and `|` scores zero, including inside
`filter()`. Before charging vectorized operators, test whether reviewers
prefer naming those predicates. Keep ordinary pipes and lookups cheap.

A quoted block scoring zero is useful when it represents data. In the probes,
`eval(quote(...))` also scores zero even when it runs the block, while
`rlang::expr(...)` scores 21 for capturing it. Four function definitions
found by base R were inside quoted or substituted expressions and were
excluded by knalr. One real example, `cli/R/ansi.R:131`, constructs a function
inside `eval(substitute(...))`. The current rules depend on direct spelling.
They cannot resolve arbitrary aliases or runtime evaluation.

## Implications for the next CLI pass

1. Show the surrounding decisions that make the highlighted line expensive.
   Three separate excerpts can repeat the same source line.
2. Prefer explaining the cost when a rewrite would be speculative. **355 of
   500** findings received the early-return tip. In `testthat/R/expect-match.R:127`
   the highlighted choice supplies words for a failure message. An early
   return there could bypass reporting. Three of the five suggestions to
   share handler recovery steps were in functions with only one handler.
3. Give anonymous callbacks their enclosing function and call site. A reviewer
   looking at `makeScope` needs to find the bookmark callback without guessing
   what `<anonymous>` means.

This evaluation measures what gets flagged. It does not show that lowering
a score improves comprehension, that any package contains a bug, or that
agents preserve behavior when following a tip. [Methods and limitations](reproduce.md).
