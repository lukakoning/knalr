# knalr

How much harder did this change make the R code to follow?

knalr is a project to build a standalone R complexity checker for code review.
It should help developers and coding agents find the specific decisions that
made a function harder to read. A second question matters when a refactor
splits a function into six helpers. How many of those helpers just pass the
same arguments on to the next one?

## Start here

- [Implementation plan](docs/plan.md) covers the CLI, Air integration, Git comparison, GitHub Action and evaluation.
- [Scoring rules](docs/scoring.md) define the initial R metric and worked examples.
- [Research and pilot results](docs/research/README.md) include the alternatives considered, evidence, sources and reproducible experiments.

The first milestone is a local Rust CLI. Git comparisons and a reusable
GitHub Action are planned. Until then, the [exploratory R script](docs/research/pilot.R)
can reproduce the draft scores with base R.

```sh
Rscript --vanilla docs/research/pilot.R docs/research/cases.R
```
