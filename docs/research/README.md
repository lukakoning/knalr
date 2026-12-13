# Evidence behind knalr

Start with the [0.3.0 follow-up](evaluation/recheck.md) and the original
[scoring evaluation](evaluation/README.md) for knalr 0.2.0.
It covers 30 CRAN packages, Shiny examples, vignette scripts and 40 R probes.
The [interactive comparison](evaluation/explore.html) shows how the limit
changes the number of findings. Download the HTML file and open it locally.

The December 2026 investigation asked which existing tools could solve the
problem and what feedback would help a reviewer spot an unhelpful refactor.
These are exploratory measurements. The original reports include draft CLI
ideas. Keep the pilot scores as recorded. Under the [current scoring rules](../scoring.md),
`silence()` in the shared fixture scores 1 for its error handler.
The [implementation plan](../plan.md) records the current decisions.

| Material | How to use it |
| --- | --- |
| [R feasibility report](report.html) | Open locally in a browser to explore 7,531 definitions by package, threshold and type of contribution. |
| [Agent and cross-language research](research.html) | Open locally to filter the tool and paper catalogs and read the experiments. |
| [49 tools and integrations](tools.csv) | Compare sources, what was tried, documented or inspected, and the idea worth borrowing. |
| [30 papers and research records](papers.csv) | Follow the links to the studies. Each row describes methods, results and limitations. Some are preprints. |
| [Reproduction guide](reproduce.md) | Run the [R pilot](pilot.R), [R cases](cases.R), [Python cases](cases.py) or [Git trial](git-trial.py). Check the [observed scores](observed.csv). |

The HTML reports are self-contained for local viewing. GitHub displays their
source. The tables and instructions are also readable directly on GitHub.

## What R users can use today

- [Jarl](https://jarl.etiennebacher.com/rules/cyclomatic_complexity),
  [cyclocomp](https://cran.r-project.org/package=cyclocomp) and
  [lintr](https://lintr.r-lib.org/reference/cyclocomp_linter.html) offer cyclomatic
  checks. [cleanr](https://cran.r-project.org/package=cleanr) and
  [PaRe](https://cran.r-project.org/package=PaRe) contribute structural measures.
- [Lizard](https://github.com/terryyin/lizard) supports R and a cognitive extension.
  In the fixture, version 1.26.1 scored three flat guards 6 without braces and
  3 with them. It missed a named shorthand function in another fixture.
  These cases motivate invariance and discovery tests.
- [goodpractice](https://cran.r-project.org/package=goodpractice),
  [rsonar](https://github.com/ddotta/rsonar) and
  [Sonar R](https://github.com/Merck/sonar-r-plugin) cover package quality
  reporting. [scilintr](https://github.com/arjunrajlaboratory/scilintr) targets
  risks in scientific code written with agents.
- [flowR](https://github.com/flowr-analysis/flowr) explores data flow.
  [astgrepr](https://github.com/etiennebacher/astgrepr) supports syntax searches.
  [SimilaR](https://journal.r-project.org/articles/RJ-2020-017/) studies clones.
  [pkgstats](https://docs.ropensci.org/pkgstats/) and
  [R Observatory](https://observe.rstats.dev/about/code-metrics) provide package context.

## Why Air

[Air 0.13.0](https://github.com/posit-dev/air/releases/tag/0.13.0) introduced
a dedicated R parser. The [parser](https://github.com/posit-dev/air/blob/0.13.0/crates/air_r_parser/Cargo.toml)
and [syntax](https://github.com/posit-dev/air/blob/0.13.0/crates/air_r_syntax/Cargo.toml)
crates provide typed nodes, ranges and diagnostics. A Git pin means maintaining
an adapter and distributing compiled binaries. [Jarl's plugin discussion](https://github.com/etiennebacher/jarl/issues/464)
explains the integration tradeoff. Its diagnostics cannot reconstruct every
function, branch and score. A standalone tool can still complement Jarl.

[tree-sitter-r](https://github.com/r-lib/tree-sitter-r) remains a viable alternative.
Its probe found all 7,531 function starts, including a default argument the first
R walker missed. On 15 deliberately difficult snippets, Air via its formatter
agreed with R's parser on acceptance in 14 cases and tree-sitter-r in nine.
This sample gives us test ideas. It cannot establish general error rates or speed.
An R package or lintr rule remains attractive for interactive experimentation.

## What we measured

- Across 741 direct R files from eight codebases, 176 of 7,531 definitions
  scored above 15. The rate ranged from about 0.94% to 10.22% across projects.
  At comparable volumes, 136 of the 176 overlapped with Jarl's 174 scores
  above 15. The reports list package versions and the separate default-limit run.
- Replaying 30 non-merge commits through
  [shinyOAuthDB 18d085d](https://github.com/lukakoning/shinyOAuthDB/commit/18d085d),
  a file-wide threshold flagged 15 commits. A new-or-worsened rule flagged two.
  Matching covered unique outer bindings by file and name. No one labelled the
  findings as defects. This is the reason to prioritize revision comparisons.
- The Rust checker revisited the same 30 commits using `--base PARENT --head COMMIT`
  on `R`. It flagged both original changes plus two definitions outside
  the original matching scope. The anonymous callback in
  [BigQuery parameter handling](https://github.com/lukakoning/shinyOAuthDB/commit/8175ee4)
  went from 22 to 24. The named
  [OpenSearch method](https://github.com/lukakoning/shinyOAuthDB/commit/557a868)
  went from 22 to 36. Four flagged commits reflect the broader coverage.
  The original replay and its results are preserved in the feasibility report.
- [Complexipy](https://complexipy.com/ai-agents/) caught a staged regression
  with a repaired working tree. Copying a helper, splitting a function and
  swallowing an error still passed the score check. These synthetic cases
  motivate separate review notes. In the R sample jscpd's clone count ranged
  from 3 to 213 depending on settings. scilintr reported 25 R030 warnings.
- A separate exploratory scan of shinyOAuth and shinyOAuthDB found 1,253
  top-level assignments to functions and 11 candidate wrappers, including
  methods and nested assignments. Restricting matches to unexported top-level
  bindings with known local targets and matching formals left one candidate.
  An exported UI function legitimately hid private options. This was a local
  snapshot, without a frozen revision or a labelled test set. It illustrates
  why forwarding needs review. Compare lintr's narrower
  [unnecessary lambda rule](https://lintr.r-lib.org/reference/unnecessary_lambda_linter.html)
  and R's [argument evaluation rules](https://cran.r-project.org/doc/manuals/r-release/R-lang.html#Argument-evaluation).

## Checking the v2 report

A follow-up check used the `R/` directories of two Shiny packages. We ran
`knalr check R --explain --format json` and counted each explicit function
once, including callbacks. Script-level scores are excluded. The short JSON
report returned the same set of functions over 15 as the full report.

| Observation | Result |
| --- | ---: |
| Functions scored | 2,459 |
| Functions above 15 | 161 |
| Of those above 15, functions spanning at most 40 lines | 7 |
| Functions spanning at least 100 lines that passed | 36 |

The two length cutoffs illustrate why a line limit would flag a different
set of functions. They are descriptive. Neither is used by knalr.

For each package we also took the latest 30 non-merge commits affecting
`R/` in the local snapshot. For each commit we ran
`knalr check R --base <parent> --head <commit> --fail --format json`.
Across 60 comparisons, 14 commits triggered review for a total of 19
regressions. All comparisons completed. Of the functions in the newer
snapshots, 18 were ambiguous matches, all within the limit. Counts include
repeat appearances across commits. These checks cover two related packages
and measure alert volume. They cannot establish accuracy or a universal limit.

## How much weight to give the research

[Muñoz Barón et al.](https://arxiv.org/abs/2007.12520) found associations with
comprehension time and subjective difficulty. [Lavazza et al.](https://doi.org/10.1016/j.jss.2022.111561)
question the extra predictive value over simpler measures. Compare against
length and branching at equal alert volume. No study in the scan establishes
15 as an R-specific threshold.

The [paper catalog](papers.csv) covers agent feedback, repeated edits, hidden
tests, downstream maintenance and R semantics. The search was targeted. Several
studies share data. Measure later task success and reviewer judgments, report
uncertainty and apply the same policy regardless of authorship. A static
checker cannot infer who wrote the code or prove it behaves correctly.
