# Reproduce the R scoring evaluation

Run from the knalr repository root. The reference build is
[60f343e](https://github.com/lukakoning/knalr/tree/60f343e2a58ec748c8064575fb30cf3cee6c0137).
The study used Windows, Python 3.10.11 (standard library), R 4.5.1,
[cyclocomp 1.1.2](https://cran.r-project.org/package=cyclocomp),
[Jarl 0.7.1](https://jarl.etiennebacher.com/rules/cyclomatic_complexity)
and knalr 0.2.0. Use a UTF-8 locale for R and a fresh cache when changing the corpus.

Put Jarl, Python and Rscript on PATH. Install cyclocomp in your R library
and build knalr or use the matching CI binary. To use a separate R library,
pass its path as the final argument to `cyclomatic.R` and `probes.py`.
On Windows add `.exe` to the path to the executable if needed.

```sh
cargo build --release --locked
python docs/research/evaluation/corpus.py target/eval
python docs/research/evaluation/measure.py target/eval target/release/knalr
Rscript --vanilla docs/research/evaluation/cyclomatic.R target/eval
python docs/research/evaluation/summarize.py target/eval
python -B docs/research/evaluation/probes.py target/eval target/release/knalr
Rscript --vanilla docs/research/evaluation/verify.R
```

Only `verify.R` runs example functions. It uses our own [synthetic probes](patterns.R)
and needs dplyr, data.table and purrr (reference versions 1.2.1, 1.18.2.1
and 1.2.2). All package and vignette sources are parsed as data. The
evaluation never installs or executes the packages it downloads.

## How the sample was built

The [manifest](packages.csv) gives a fixed, purposive sample of CRAN
source releases and their SHA-256 digests. The downloader tries the CRAN
mirror and then its Archive directory. If a file is unavailable, supply the
same verified tarball in the cache. An updated release is a different study.

- **Package** includes regular `.R` and `.r` files directly under `R/`.
  Retain generated and copied files. The results describe code encountered
  in each distribution. Shared helper functions can appear repeatedly.
- **Examples** covers regular R files under `inst/examples/` and
  `inst/examples-shiny/` in shiny, bslib, shinyWidgets, shinyjs and
  shinyvalidate. Include helper files and UI definitions.
- **Vignettes** covers R scripts shipped under `inst/doc/` in the same 30
  releases. Ignore narrative text, R Markdown and commented chunks.

The corpus excludes tests, reverse dependencies and repository-only files.
The three groups stay separate. Count explicit closures as functions,
including nested callbacks, defaults and shorthand lambdas. Keep executable
top-level code in separate script rows. A file with no script-level points
has no script row. An individual script can combine independent examples.

## Comparing tools

`measure.py` passes the same explicit files to both CLIs in batches of 100.
It checks file coverage and uses [the Jarl configuration](../jarl.toml)
with only cyclomatic complexity enabled and a reporting threshold of 1.
Jarl scores below its reporting floor and any skipped functions remain
blank. Jarl's byte ranges are converted to one-based Unicode positions.
The base R walker uses source references, including byte offsets for tabs.
Pass each complete parsed function to `cyclocomp::cyclocomp()`. That tool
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
