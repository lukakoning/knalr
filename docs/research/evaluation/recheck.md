# R scoring follow-up for knalr 0.3.0

We reran all 2,377 files and 40 R probes from the [original evaluation](README.md).
The limit remains 15. Shiny bodies and purrr mapping formulas can now have
their own scores, so the number of scored regions has grown.

| Group | Regions in 0.2.0 | Regions in 0.3.0 | Existing scores changed | Above 15 before → after |
| --- | ---: | ---: | ---: | ---: |
| Package R code | 20,533 | 20,684 | 47 | 500 → 501 |
| Shiny examples | 206 | 664 | 41 | 1 → 0 |
| Vignette scripts | 332 | 336 | 0 | 0 → 0 |

Counts exclude top-level script scores. Three script findings remained.
Two previously scored regions crossed the limit.

- In `rlang/R/nse-defuse.R:444`, `endots()` rose from 14 to 18. Two vector
  masks repeat the same group of alternatives. Each switches between
  `&` and `|`. A single operator family stays free.
- In bslib’s `build-a-box` example, `server_value_box()` fell from 17 to
  zero in the enclosing function. Its deferred bodies scored 4, 11 and 2
  for the observer, reactive and render logic that contributed those points.
  This makes separate decisions easier to find. It cannot measure dependencies
  between observers.

## Changes in the probes

Scores below are the highest individual score in each example, including
its children. [Source](patterns.R) · [Original scores](patterns.csv)

| Pattern | Before | After |
| --- | ---: | ---: |
| Six nested `data.table::fifelse()` calls | 0 | 21 |
| Native or magrittr pipe into a conditional | 2 | 3 |
| Piped version of the CI boundary example | 14 | 16 |
| One-sided purrr mapping formula under a guard | 10 | 6 |
| Three independent Shiny observers | 18 | 6 |
| Overlapping masks in `case_when()` | 0 | 8 |
| Alternating vector operators, alone or in `filter()` | 0 | 5 |
| Immediately evaluated `quote()` | 0 | 21 |
| Stored `rlang::expr()` | 21 | 0 |

The direct version of the CI example scores 16 in both builds. Changing
the pipe spelling now has no effect on a Git comparison. The nested
`ifelse()`, `if_else()` and `fifelse()` examples all score 21. Flat lookups,
simple filters and flat `case_when()` mappings stay cheap.

## Object systems and reports

The new labels identified 57 direct `S7::method()` assignments in ggplot2
and 77 `setMethod()` definitions in lme4. The [fixture](../../../tests/fixtures/methods.R)
checks S3 dispatch, S4 signatures, S7 validation and multiple dispatch.
It ran with R 4.5.1 and S7 0.2.1 and 1.0.1. All 37 files under `R/` in
[the S7 1.0.1 source distribution](https://cran.r-project.org/package=S7)
also parsed successfully in a separate check outside the 30-package cohort.
This verifies example syntax and naming. Methods generated only at runtime
have no direct definition for a source checker to inspect.

The CLI reports enclosing locations and shows each highlighted line once.
A tip is optional. There were 118 tips for the 501 package findings, down
from 500 tips for 500 findings. None of the 355 prior early-return suggestions
survived the stricter test for terminal guards. The rule still offers that
tip for a nested guard at the end of a function. Independent review is needed
to judge whether the remaining advice is useful.

## Reproduce

First [build the original cache](reproduce.md) with the pinned 0.2.0
checker. Keep its JSON and source tree. Build the new checker and run
the following commands from the project root. The R smoke test requires
S7. Only the small fixture supplied by knalr is executed.

```sh
cargo build --release --locked
python docs/research/evaluation/recheck.py target/eval target/release/knalr
Rscript --vanilla docs/research/evaluation/verify-methods.R
cargo test --locked
```

The [comparison script](recheck.py) matches existing scores by file, line
and column on identical sources. The Git checks use different snapshots
and match by name, role and syntax. The older tables and interactive chart
remain fixed at the original 0.2.0 results.
