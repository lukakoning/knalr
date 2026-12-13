# knalr

knalr explains cognitive complexity in R code. It shows which branches,
loops and short-circuit conditions contribute to each function's score.
It uses [Air's parser](https://github.com/posit-dev/air) and never executes
the R code it reads. The binary works without R, Air or Jarl installed.

## Try it

Download an early build from a completed
[main branch CI run](https://github.com/lukakoning/knalr/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush).
Choose the artifact for your platform. Each archive contains the executable
and its SHA-256 checksum. After extracting it on Linux or macOS, run
`chmod +x knalr`. These are development builds.

To build locally, install a recent stable Rust toolchain (1.94 or newer)
and Git. From a checkout, run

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

## Review a change

Run these commands from a Git working tree. Paths default to the current
directory, including its subdirectories.

```sh
knalr check --staged --fail
knalr check R --base HEAD --explain
knalr check --base origin/main --head HEAD --format json
```

| Mode | Baseline | Candidate |
| --- | --- | --- |
| `--staged` | HEAD | Git index only, even if a staged file was edited again |
| `--base REV` | The specified commit | Working files including untracked R files Git would add |
| `--base REV --head REV` | Merge base of the revisions | Exact head commit, independent of local edits |

Only changed `.R` and `.r` paths participate. Git determines the file set.
Both sides use the same scoring rules. A finding requires a **new or
increased score ending above the limit**. At 15, a rise from 15 to 16
or from 25 to 26 counts. A drop from 28 to 25 passes. Add `--fail` to
enforce this policy. No R changes is a successful comparison.

The matcher uses file, enclosing scope and binding or callback role. Unique
token sequences can identify moves and renames across changed files.
Renaming and editing a function at once can appear as a removal and addition.
Ambiguous matches appear for review and never block. The highlighted point
is the largest extra occurrence of a contribution kind and cost. It may
share a kind and cost with an existing point.

Use `--explain` for all regions in changed files. JSON provides the baseline
SHA, head SHA or snapshot type, changes with both sides and their contributions,
regression flags and errors. Missing commits, unavailable history, unsupported
file types and malformed R on either side give exit 2. Comparisons require
Git and an existing base commit.

## Review argument forwarding

When a refactor splits one callback into six helpers, a lower score may hide
extra layers of calls. From an R package root, run

```sh
knalr check R --forwarders
knalr check R --staged --forwarders
knalr check --base HEAD --forwarders --format json
```

In Git mode run from the package root with the default path or `R`.
knalr indexes direct package sources and `NAMESPACE` on both sides, so
an untouched helper can be the target of a new wrapper. It reports only
new routes, identified by the sequence of function names and argument
count. Existing routes stay quiet when a definition moves. Both snapshots
must have a readable `NAMESPACE`. This extra scan is opt-in.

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

## GitHub Action

Save this as `.github/workflows/knalr.yml`. The default is advisory. This
example pins both actions and checks out enough history to find the merge base.

```yaml
name: R complexity
on: pull_request
permissions:
  contents: read

jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          fetch-depth: 0
          persist-credentials: false
      - uses: lukakoning/knalr@c10f414ce16effe423ade82d4f88ae23025bd9d6
        with:
          max-complexity: '15'
          fail: 'false'
          # Enable for packages with explicit NAMESPACE exports on both sides.
          # forwarders: 'true'
```

The Action compares the pull request head to its merge base with the target
branch. It builds the locked Rust CLI from the Action revision on the Ubuntu
runner and uses Python 3 to render the result. It reads Git blobs without
executing project R code. No package installation or write token is needed.
The first build takes longer than using a downloaded binary.

Review the annotations and job summary, or download `knalr-report` for the
full CLI JSON. Set `fail: 'true'` to enforce complexity regressions.
Forwarding notes stay advisory. Incomplete analysis fails the job even in
advisory mode. Protect the workflow in code review so policy edits remain visible.

For other events supply both `base` and `head`. Use `working-directory` to
select a package within a repository. Set a distinct `artifact-name` for each
invocation in a workflow run. Step outputs `regressions` and `report` provide
the number of regressions and the runner-local JSON path.

## Project background

- [Implementation plan](docs/plan.md) covers the CLI, Air integration, Git comparison, GitHub Action and evaluation.
- [Scoring rules](docs/scoring.md) define the initial R metric and worked examples.
- [Research and pilot results](docs/research/README.md) include the alternatives considered, evidence, sources and reproducible experiments.

The [exploratory R script](docs/research/pilot.R) reproduces the draft
scores independently using base R.

```sh
Rscript --vanilla docs/research/pilot.R docs/research/cases.R
```
