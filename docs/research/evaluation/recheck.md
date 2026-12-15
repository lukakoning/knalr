# What changed in knalr 0.3.0?

A Shiny server can contain several small observers. Version 0.3.0
started scoring them separately, so a report can point to the observer
that needs attention. The same applies to formulas in purrr calls.

Both versions checked the same [2,377 R files](reproduce.md) at a
limit of 15. The table counts functions and callbacks.

| Code | Scores in 0.2.0 | Scores in 0.3.0 | Existing scores that changed | Above 15 before → after |
| --- | ---: | ---: | ---: | ---: |
| Package R code | 20,533 | 20,684 | 47 | 500 → 501 |
| Shiny examples | 206 | 664 | 41 | 1 → 0 |
| Vignette scripts | 332 | 336 | 0 | 0 → 0 |

Three scripts also exceeded 15 in both versions. Two of the functions
that already had a score crossed the limit.

- In `rlang/R/nse-defuse.R:444`, `endots()` rose from 14 to 18. Two vector
  filters repeat the same alternatives. Each mixes `&` and `|`.
- In bslib’s `build-a-box` example, `server_value_box()` fell from 17 to
  zero. The observer scored 4, the reactive expression 11 and the
  output 2. Those scores tell you little about how the parts interact.

## Examples that changed score

Each row shows the highest score in one [R example](patterns.R),
including any functions inside it. The [original results](patterns.csv)
cover all 40 examples.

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

The direct version of the CI example scores 16 in both builds.
With 0.3.0, adding a pipe leaves that score unchanged. The nested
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

Version 0.2.0 suggested a rewrite for all 500 findings, including 355
suggestions to return early. That advice could be wrong if the function
still had work to do. Version 0.3.0 only suggests an early return for
nested checks at the end of a function. It offered 118 tips in total
for 501 findings.

## Reproduce

First [build the original cache](reproduce.md) with the pinned 0.2.0
binary. Keep its JSON and source tree. Use the path to the
[0.3.0 binary](https://github.com/lukakoning/knalr/releases/tag/v0.3.0)
below. The R examples require S7.

```sh
python docs/research/evaluation/recheck.py target/eval /path/to/knalr-0.3.0
Rscript --vanilla docs/research/evaluation/verify-methods.R
```

The [comparison script](recheck.py) matches existing scores by file, line
and column on identical sources. The Git checks use different snapshots
and match by name, role and syntax. The [current comparison](README.md)
uses knalr 0.4.0.
