# What knalr flagged in 30 R packages

With the default limit of 15, knalr 0.4.0 flagged **504 of 20,689
functions and callbacks** in the `R/` folders of [30 CRAN packages](packages.csv).
That's about one in 41. The sample includes packages as different as
dplyr and survival, so the rate for your own project could look quite
different.

## Two functions that both scored 18

In data.table's `transpose()`, you can pass a column name or a column
number to `make.names`. The function checks the input, uses that column
for the output names and removes it from the data. To follow the last
step, you need to remember what happened to the column earlier.

In survival's `print.survcheck()`, several sections print a count followed
by either “id” or “ids”. Each section makes sense on its own. Asking an
agent to get the score below 15 could turn a straightforward print method
into a collection of small helpers.

| Function | Lines | knalr | jarl |
| --- | ---: | ---: | ---: |
| `data.table::transpose()` | 24 | 18 | 12 |
| survival's `print.survcheck()` | 61 | 18 | 9 |
| `shiny::testServer()` | 67 | 13 | 13 |

`testServer()` passes knalr's default check. It still takes some care to
follow how the test environment changes depending on whether you're
testing a Shiny module or a whole app.

A useful question for a coding agent is “Which earlier decisions do
you have to remember to understand this line?” In the print method,
the answer might be “none”.

## Does jarl flag the same functions?

Often. Of the 504 functions knalr flagged, **394** also appeared among
the 504 highest [jarl cyclomatic complexity scores](https://jarl.etiennebacher.com/rules/cyclomatic_complexity).
That leaves 110 functions on each list that didn't appear on the other.

The comparison uses the same number of functions for each measure
because a score of 15 means something different in each tool.

| Pick the 504 functions with the highest… | Also on knalr's list |
| --- | ---: |
| jarl cyclomatic complexity | 394 |
| cyclocomp score | 372 |
| Nesting depth | 339 |
| Line count | 296 |

Ties affect the exact counts. For jarl, 49 functions shared the last
qualifying score of 14. Depending on which came first, the overlap
could range from 391 to 404. See the [full results](overlap_v4.csv)
and [how the comparison handles ties](reproduce.md#comparing-tools-in-the-original-run).

Length alone misses some short functions. Of the 504 knalr findings,
48 fit in 40 lines or fewer, including `transpose()`. The
[scoring examples](../../scoring.md) show how the same edit can lower a
knalr score and raise a jarl score.

## What happens if you change the limit?

| Flag scores above | Functions and callbacks | Files affected |
| ---: | ---: | ---: |
| 10 | 840 | 530 |
| 12 | 682 | 448 |
| **15** | **504** | **359** |
| 18 | 393 | 286 |
| 20 | 359 | 265 |
| 25 | 271 | 207 |

Lowering the limit from 15 to 12 adds 178 findings. Which package you
check matters too. At 15, knalr flagged 10 of 958 functions and callbacks
in dplyr and 133 of 769 in survival.

[Download the interactive comparison](https://raw.githubusercontent.com/lukakoning/knalr/main/docs/research/evaluation/explore.html)
and open it in a browser to try the six limits, or see the
[table for all 30 packages](by_package_v4.csv).

These counts cover all 2,145 R files in the packages' `R/` folders.
A [pull request check](../../setup.md#github-pull-requests) only flags
new functions above the limit or existing ones whose score increased
and now exceeds it. You can start using it on a package that already
has complicated functions.

## How much weight should you give a finding?

One AI reviewer read [30 functions](review.csv), six from each of five
score ranges. Of the 18 above 15, the reviewer wanted a closer look at
14, was unsure about three and would leave one alone. The reviewer also
wanted to revisit three of the 12 that passed.

The sample deliberately includes plenty of high scores. It can't tell
you how often an R developer would agree with knalr, or whether following
a suggestion makes the code easier to maintain.

## Data and earlier versions

The [reproduction guide](reproduce.md) explains how to rerun the comparison
with knalr 0.4.0, jarl 0.7.1 and cyclocomp 1.1.2. The package rankings
exclude Shiny examples, vignette scripts and tests. The
[0.4.0 test results](v4.md#what-changed-in-test-files) show what happened
when knalr started scoring each `test_that()` block separately.

The original 0.2.0 run flagged 500 functions. Its [package counts](by_package.csv)
and [overlap table](overlap.csv) remain available. The [0.3.0 results](recheck.md)
cover the changes to Shiny, pipes and vectorised conditions. All 30
functions in the original review kept the same scores in 0.4.0.
