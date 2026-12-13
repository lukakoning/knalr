# knalr

knalr explains cognitive complexity in R code. It shows which branches,
loops and short-circuit conditions contribute to each function's score.
It uses [Air's parser](https://github.com/posit-dev/air) and never executes
the R code it reads. The binary works without R, Air or Jarl installed.

## Try it

This is an early source build. Install a recent stable Rust toolchain
(1.94 or newer) and Git. From a checkout, run

```sh
cargo run --locked -- check docs/research/cases.R --max-complexity 3
```

```text
docs/research/cases.R:1:11  nested  score 6  [above 3]
Files scored: 1   Above 3: 1   Errors: 0
```

Three nested decisions cost 1 + 2 + 3. The same three tests written as
sequential early exits score 3, which passes at this limit.

```sh
cargo install --locked --path .
knalr check R
knalr check R --explain
knalr check R tests --format json --max-complexity 15 --fail
```

- Scan one or more files or directories. The default is the current directory.
  Directory scans include `.R` and `.r` files, respect local ignore files and
  skip hidden entries, symlinks, `renv`, `packrat`, `node_modules` and `target`.
- Text shows scores above the limit, which defaults to 15. Use `--explain`
  for every function, including anonymous callbacks and defaults. Top-level
  control flow appears separately as `<script>`.
- JSON schema version 1 includes all scored files, regions, point contributions
  and errors. Positions count lines and Unicode characters from 1.
- By default findings are advisory (exit 0). With `--fail`, a score strictly
  above the limit returns 1. Incomplete analysis, invalid input and finding
  no R files return 2. Parse errors take precedence over findings.

Git comparisons and a reusable GitHub Action are planned. An absolute
threshold can flag unchanged code. Start with advisory runs.

## Review argument forwarding

When a refactor splits one callback into six helpers, a lower score may hide
extra layers of calls. From an R package root, run

```sh
knalr check R --forwarders
```

For example, consider three internal functions in `R/callback.R`.

```r
handle <- function(code, state) process(code, state)
process <- function(code, state) finish(code, state)
finish <- function(code, state) list(code = code, state = state)
```

The three scores are zero. The optional check reports the chain once.

```text
[forwarding-chain] 2 arguments passed unchanged
  R/callback.R:1:11  handle
  R/callback.R:2:12  process
  R/callback.R:3:11  finish
```

A single wrapper gets a `redundant-forwarder` note. Check whether each name
describes a meaningful boundary. These findings remain advisory with `--fail`.
JSON exposes them in `forwarding`, which is null when disabled or incomplete.

The first version expects one package root or its `R` directory and a
`NAMESPACE` with explicit exports. It compares top-level functions in
direct `R` files. Both signatures must agree, including default expressions.
It skips exported wrappers, possible dotted methods, `...`, ambiguous
bindings, cycles and calls that change arguments. `exportPattern()` is
unsupported and yields an incomplete check. Dynamic bindings, implicit
dispatch and the author's intent remain outside this check.

## Project background

- [Implementation plan](docs/plan.md) covers the CLI, Air integration, Git comparison, GitHub Action and evaluation.
- [Scoring rules](docs/scoring.md) define the initial R metric and worked examples.
- [Research and pilot results](docs/research/README.md) include the alternatives considered, evidence, sources and reproducible experiments.

The [exploratory R script](docs/research/pilot.R) reproduces the draft
scores independently using base R.

```sh
Rscript --vanilla docs/research/pilot.R docs/research/cases.R
```
