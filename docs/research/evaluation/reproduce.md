# Reproduce the 30-package comparison

## Compare the development build with 0.7.0

See the [scoring version 3 results](scoring-v3.md) for the observed changes.
Use the same [locked sources](packages.csv) and a full Git checkout.
The script also scans a local `target/eval/notebooks` folder if present.
It writes `audit-*.json` to the cache and leaves the historical reports intact.
Supply `--repo PATH --revision SHA` to replay the first-parent history of
another local repository. Use a fresh cache or one dedicated to this corpus.

```sh
cargo build --locked --release
python -B docs/research/evaluation/audit.py target/eval /path/to/knalr-0.7.0 target/release/knalr
```

For scoring version 3 the audit also checks the units and scores in
`--summary` against `--explain`, the short report's selection of findings
and the location of each tip among the highlighted contributions.

## Compare the development build with 0.6.0

For the [scoring version 2 results](scoring-v2.md), use 0.6.0 as the
first binary and the release build from `e0ba7ab` as the second.

## Package sources and the original results

Run these commands from the current knalr repository root. The original
comparison used the 0.2.0 binary from commit
[60f343e](https://github.com/lukakoning/knalr/tree/60f343e2a58ec748c8064575fb30cf3cee6c0137).
The study used Windows, Python 3.10.11 (standard library), R 4.5.1,
[cyclocomp 1.1.2](https://cran.r-project.org/package=cyclocomp),
[jarl 0.7.1](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
and knalr 0.2.0. Use a UTF-8 locale for R and a fresh cache when changing the corpus.

Put jarl, Python and Rscript on PATH. Install cyclocomp in your R library
and use that binary in place of `/path/to/knalr-0.2.0` below. To use a separate R library,
pass its path as the final argument to `cyclomatic.R` and `probes.py`.
On Windows add `.exe` to the path to the executable if needed.

```sh
python docs/research/evaluation/corpus.py target/eval
python docs/research/evaluation/measure.py target/eval /path/to/knalr-0.2.0
Rscript --vanilla docs/research/evaluation/cyclomatic.R target/eval
python docs/research/evaluation/summarize.py target/eval
python -B docs/research/evaluation/probes.py target/eval /path/to/knalr-0.2.0
Rscript --vanilla docs/research/evaluation/verify.R
```

Only `verify.R` runs example functions. It uses the [40 small examples](patterns.R)
and needs dplyr, data.table and purrr (reference versions 1.2.1, 1.18.2.1
and 1.2.2). The scripts read package and vignette source files as text.
They never install or run the packages they download.

## Reproduce the 0.4.0 tables

Keep the same source files, `paths.txt`, `jarl.json` and `cyclomatic.csv`
in `target/eval`. Supply the path to the
[0.4.0 binary](https://github.com/lukakoning/knalr/releases/tag/v0.4.0).

```sh
python -B docs/research/evaluation/tables_v4.py target/eval /path/to/knalr-0.4.0
```

[The script](tables_v4.py) writes [package counts](by_package_v4.csv)
and [ranking overlaps](overlap_v4.csv) to the cache. It also checks
that the scores in the [30 review notes](review.csv) still match.

The package counts include 20,689 functions and callbacks. The rankings
use the 20,534 functions that
both knalr and R's parser could identify by file, line and column.
The remaining 155 include Shiny expressions and formula callbacks.
None of those 155 scored above 15. The rankings therefore compare 504
functions per measure, using the same tie rules as the original run.

For the additional test files, follow the [0.4.0 comparison](v4.md#reproduce-the-comparison).

## How the sample was built

The [package list](packages.csv) gives the selected CRAN releases and
their SHA-256 checksums. The downloader tries the CRAN
mirror and then its Archive directory. If a file is unavailable, supply the
same verified tarball in the cache. A newer release can give different results.

- **Package** includes regular `.R` and `.r` files directly under `R/`.
  Retain generated and copied files. The results describe code encountered
  in each distribution. Shared helper functions can appear repeatedly.
- **Examples** covers regular R files under `inst/examples/` and
  `inst/examples-shiny/` in shiny, bslib, shinyWidgets, shinyjs and
  shinyvalidate. Include helper files and UI definitions.
- **Vignettes** covers R scripts shipped under `inst/doc/` in the same 30
  releases. Ignore narrative text, R Markdown and commented chunks.

The original sample excludes tests, reverse dependencies and repository-only files.
The three groups stay separate. Count explicit closures as functions,
including nested callbacks, defaults and shorthand lambdas. Keep executable
top-level code in separate script rows. A file with no script-level points
has no script row. An individual script can combine independent examples.

## Comparing tools in the original run

`measure.py` passes the same explicit files to both CLIs in batches of 100.
It checks file coverage and uses [the jarl configuration](../jarl.toml)
with only cyclomatic complexity enabled and a reporting threshold of 1.
jarl scores below its reporting floor and any skipped functions remain
blank. jarl's byte ranges are converted to one-based Unicode positions.
The base R walker uses source references, including byte offsets for tabs.
The script passes each complete function to `cyclocomp::cyclocomp()`. That tool
can include inner decisions in the outer score. knalr scores each separately.

Join on path, line and column of the function keyword. Require every knalr
function to have a matching R definition. Quoted definitions may appear
only in the other tools. No line-number guessing or substituting zero for
unreported scores. Compare the top 500 of each ranking with knalr's 500
findings above 15 in the package group. Break ties by path, line and column.
The minimum and maximum overlap reassign the tied slots in the least and
most favorable order. Lines are the inclusive physical span, including
comments, blanks and nested functions. Depth is knalr's own maximum nesting.

## Reviewing the examples

`summarize.py` draws six package functions per band (8–12, 13–15, 16–20,
21–30, 31–50). For repeatability, sort by SHA-256 of `path|line|column`
and take the first six in each band. Mix their order using the suffix of
each digest after 16 characters. The script verifies the reviewed keys
against this sample. The [judgments](review.csv) are qualitative notes by
one AI reviewer. They cannot be recreated from scores.

The first pass used compact source excerpts with identifiers and locations
visible and the scores hidden. The reviewer had already seen aggregate
results and some individual scores during data checks. This was an exploratory
code review, with no independent raters, author interviews or correctness tests.

- **review** means interacting decisions justify tracing a concrete path or
  checking a possible simplification before merging.
- **mixed** means a local question remains but the overall structure may be
  appropriate.
- **leave** means the flow is readable enough to keep without a complexity
  finding. Other concerns such as duplication may still exist.

Keep the generated `functions.csv`, `scripts.csv`, JSON, tarballs and source
trees in the ignored cache. `review_scores.csv` joins the notes to scores.
`by_package.csv`, `overlap.csv` and `patterns/patterns.csv` contain the
small tables needed to check the published results.
