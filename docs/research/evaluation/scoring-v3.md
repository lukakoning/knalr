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

## Optional review notes and callback fixes

The Windows release build at `6cab0db` retained all 507 default findings
from `6e54706` on the same five samples. No units crossed 15 in either
direction. The [optional review notes](../../setup.md#optional-review-notes)
picked out 42 additional passing units, 13 of which scored zero.

| Sample | Files scored | Units | Above 15 | Additional passing units | Of those, scoring zero |
| --- | ---: | ---: | ---: | ---: | ---: |
| Package R, examples and vignette scripts | 2,377 | 21,854 | 501 | 28 | 3 |
| Test files | 1,477 | 19,384 | 6 | 5 | 2 |
| Local notebooks | 149 | 702 | 0 | 1 | 0 |
| Public exploratory analyses | 118 | 507 | 0 | 1 | 1 |
| Public Shiny examples | 293 | 905 | 0 | 7 | 7 |
| Total | 4,414 | 43,352 | 507 | 42 | 13 |

The expanded reports added 23 units. Only two previously reported scores
changed. In dbplyr's `R/query-rf-join.R` at line 220, `sql_rf_join_vars()`
went from 3 to 1. Its `map2_dfr()` formula now owns the other two points.
In stringr's `test-replace.R` at line 87, a test went from 1 to 0 as the
replacement formula took its own point.

The 42 units received 45 notes. There were 16 shared Shiny values with
multiple writers, 15 chains of tests of the same name, 11 units reaching
decision depth four or greater, two units with covered cases and one
with nested table preparation. Counting covered cases in tests would
have added six more units, all in dplyr tests exercising diagnostics.
Those observations remain in the expanded reports.

Run the [audit](reproduce.md#compare-the-development-build-with-070)
with the two builds for the first three samples. It checks that notes leave
the default findings intact. For the public examples at the revisions
above, compare the default, `--advisories`, `--summary` and `--explain`
views with `--format=json`. The same five public analysis files had parse
errors and were excluded. The local notebooks require the original files.

These counts measure review volume. The selection criteria were chosen
after inspecting the samples. The [study](study.md) now compares prediction
errors, time for correct answers and requests to simplify separately.
Independent reader results are still needed.

## Following decisions, groups and joins

On the same five samples, Windows release builds `e8639e4` and `5408ed3`
returned identical default JSON reports and exit codes. The same five
public analyses had parse errors. Across 4,414 scored files, all 43,352
units kept their scores and contributions. The same 507 exceeded 15.

With `--advisories`, the number of passing units selected for review
rose from 42 to 55. Of those 55, 21 scored zero. All 42 previously
selected units remained in the report.

- Three package functions gained a note about adjacent decisions linked
  by different names. In sf's `db_find_srtext()`, a longer chain
  replaced an existing note about tests of one name.
- One package function and nine public analysis chunks gained a note
  about aggregation after a join. Eight of the nine chunks scored zero.
  In `2022_09_06_legos.Rmd`, the join on line 148 feeds the count on
  line 153 through `set_parts`. Checking for repeated rows still
  requires knowledge of the data.
- In `--explain`, the checker linked 83 more calls to their grouping
  and 13 calculations to joins. The latter include two in test files
  and ten across the nine analysis chunks.

To repeat the comparison, run `knalr check . --format=json` with each
build in each sample directory, then repeat with `--advisories` and
`--explain` separately. Match units by path, starting line and column,
and unit type. The counts measure how often a reviewer sees a note.
The [reader study](study.md) can test whether the links help readers
predict what the code does.
