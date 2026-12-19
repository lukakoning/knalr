# Scoring version 3 compared with CLI 0.7.0

The [audit](reproduce.md#compare-the-development-build-with-070) found
the same 507 units above 15 with 0.7.0 and the 0.8.0-dev release build
at `29ec84b` on Windows. The expanded reports exposed 271 more scripts
and chunks with observations and seven more callbacks. No existing units
disappeared or changed type. Each score matched the sum of its contributions.

| Sample | Files scored | Units in 0.7.0 | Units in development | Newly above 15 | Cleared | Still above 15 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [30 packages](packages.csv), examples and vignette scripts | 2,377 | 21,831 | 21,852 | 0 | 0 | 501 |
| Direct testthat files from the same archives | 1,477 | 19,306 | 19,363 | 0 | 0 | 6 |
| Local notebooks | 149 | 502 | 702 | 0 | 0 | 0 |

## What changed for reviewers

- The only score change among previously reported units was in dbplyr's
  `test-tidyeval-across.R` at line 492. Combining `if_any(c(a, b))` with
  another condition using `&` went from 0 to 2. All seven newly identified
  formula callbacks scored zero in this sample. The [R checks](../../../.github/verify-semantics.R)
  and [scorer tests](../../../tests/scoring.rs) also exercise nested
  examples where callback ownership, quoting or a vector choice can move points.
- Of 20,690 package bodies, 490 contained a test that read a value the
  preceding `if` could change. There were 694 links. Of those 490 bodies,
  309 passed the limit. These include routine input normalisation. The
  links give a reviewer the two locations without adding points.
- Of 498 over-limit package bodies, 68 now have a tip, down from 111.
  The short report marks the tip's target in every case. The checker
  no longer suggests an aggregation for an arbitrary loop. For example,
  ggplot2's `compute_group()` in `R/stat-ydensity.R` interpolates columns.
- In the local sample, `--explain` now shows 196 top-level chunks with
  joins, grouping or in-place updates, up from one. Both the visibility
  of zero-point chunks and the set of recognised operations changed.
  The sample requires the same local files. Of 167 notebooks, 149 had
  selected R code.

The development build's `--summary` and `--explain` agreed on units
and scores across all three samples. The short report selected exactly
the over-limit units. Replaying 14 non-root commits touching R sources
on this repository's first-parent history through `855c804` gave 12
regressions with each binary. The history mainly covers fixtures and
installers. Projects with separate limits for callbacks and functions
can get different results from a change in which unit owns a decision.

## Checking project weights

The [configurable weights](../../setup.md#scoring-weights) build at
`9e8b9e3` reproduced the saved default `--explain --format=json`
reports across all 4,003 files above, including the individual
contributions in 41,917 units.

On the 20,690 package bodies alone, changing just `[weights]` to set
`nesting = 0` reduced the count above 15 from 498 to 336. Each resulting
score equalled the number of contributions. Setting every rule in the
[template](../../../examples/knalr.example.toml) to zero gave all 20,690
bodies a score of zero. These checks show how a weight change affects
review volume. They cannot tell us whether the 162 findings that dropped
out were useful.

## Additional checks on public examples

For each linked revision, the check used visible `.R`, `.Rmd` and
`.qmd` files from the source archive, ignoring case. The checker read
the files without executing them. Expanded views listed the same units.

- In [data-screencasts](https://github.com/dgrtwo/data-screencasts/tree/0e47c703eddc7b07ab9c65403755d21c87b3897a),
  118 files yielded 38 joins with a link to the preparation of the second
  table. In `malaria.Rmd`, the join on line 86 points to line 87 and the
  join on line 88 points back to line 82. Five more files had parse errors
  and were excluded.
- In [shiny-examples](https://github.com/rstudio/shiny-examples/tree/8d558967d65e00dbb1f17ed18c46b1d4c4722016),
  293 files yielded seven units declaring shared state with multiple writers.
  In `106-plot-interaction-exclude/app.R`, three observers write
  `vals$keeprows`. The report lists them alongside the plot and two
  observers that read the field.

These are counts of source patterns and changes in checker behaviour.
The [reader study](study.md) still needs independent ratings to establish
whether the references improve prediction accuracy or reading time.
