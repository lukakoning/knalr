# Scoring version 2 compared with CLI 0.6.0

I ran [the comparison](reproduce.md#compare-the-development-build-with-060)
on Windows with the published 0.6.0 binary and a release build of
0.7.0-dev at e0ba7ab. Both used the same files, `--explain` and a uniform
limit of 15. Neither reported an input error. Every reported score equalled
its full contribution sum.

| Sample | Files scored | Regions before | Regions after | Newly above 15 | Cleared | Still above 15 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 30 packages, examples and vignette scripts | 2,377 | 21,831 | 21,831 | 0 | 0 | 501 |
| Direct testthat test files | 1,477 | 19,299 | 19,306 | 0 | 0 | 6 |
| Separate local notebook sample | 149 | 502 | 502 | 0 | 0 | 0 |

## What changed

- In the first group 40 returned closures moved from callback to function.
  Projects with different limits for those units can see different outcomes.
  The only score change was `[.data.table` at line 150 of `R/data.table.R`,
  from 1,817 to 1,818. Its quoted binding calls itself on line 887.
- Seven new purrr callbacks own their own decisions. In `test-reduce.R`
  the test on line 176 dropped from 2 to 0 and the callback on line 178
  scored 2. The other six new callbacks scored zero.
- Of 498 over-limit package bodies, 435 now have an explanation of the
  nesting cost they share. 111 have a suggestion, up from 62. These counts
  measure coverage. They tell us nothing about the usefulness of the advice.
- Of 167 local notebooks, 149 had selected R chunks. The new build selected
  2,105 chunks, including five with uncertain eval settings, and skipped
  154 disabled chunks. This convenience sample is separate from the locked
  corpus and is only reproducible with the same local files.

## Replaying edits

I also replayed 14 non-root commits touching R files on knalr's first-parent
history through `855c804`. Both versions reported 81 additions, 3 increases,
17 modifications and 26 unchanged regions. Neither reported an ambiguous
record among the 127 records. Both recorded 12 regressions at limit 15.
This small history mostly exercises installers and fixtures. It gives little
evidence about how well comparisons work in application projects.

The comparison uses file, position and script status to pair regions within
unchanged source files. It reports additions and removals separately. The
Git replay uses each CLI's own matcher. These checks cannot establish whether
a reviewer would understand code more accurately or request a useful edit.
The [reader study protocol](study.md) describes how to test those questions.
