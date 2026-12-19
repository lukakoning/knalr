# Contributing to knalr

Use Rust 1.94 or newer and Git. Run these checks from the repository root.
The first build fetches pinned Air and Biome revisions.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked -- check docs/research/cases.R --max-complexity 6 --fail
```

## Changing a scoring rule

1. Start with a small R example and its expected owner, position and score.
   Include a second spelling when a pipe, naming or parentheses should
   preserve the result. Add a case where the rule should stay silent.
2. Keep each decision in one region. Check that the full contributions sum
   to its score, children have independent limits and a score equal to
   the limit passes. Preserve original file coordinates and avoid executing
   the user's R code.
3. For a Git change, check both snapshots, the match, the regression flag
   and the exit status. Test ambiguous matches and incomplete input too.
4. Route each new charge through the [rule index](src/score/rules.rs).
   Update the [settings template](examples/knalr.example.toml), the
   [weight checks](tests/weights.rs) and the [report schema](docs/report.schema.json).
5. Update the [scoring guide](docs/scoring.md) and its executable examples.
   Keep experimental observations advisory. Measure crossings in both
   directions on the [locked corpus](docs/research/evaluation/reproduce.md)
   before proposing a default change. Describe any new assumptions.

## Integration checks

Use a recent R with knitr, shiny, purrr, data.table, R6, rlang, dplyr,
S7 and jsonlite. These checks execute repository fixtures only.
For the JSON validation use Python 3 with jsonschema 4. On Windows append
`.exe` to the CLI path.

```sh
cargo build --locked
Rscript --vanilla .github/verify-semantics.R target/debug/knalr
Rscript --vanilla docs/research/evaluation/verify.R
Rscript --vanilla docs/research/evaluation/verify-methods.R
python .github/test-reports.py target/debug/knalr
python .github/sync-release.py
```

CI also runs the Rust tests on 1.94.1. On newer Rust versions Cargo can
report a future incompatibility in `proc-macro-error2 2.0.1` through
Biome's macros. Check `cargo tree -i proc-macro-error2` and the report ID
printed by Cargo when updating the pinned parser dependencies.
See [release instructions](docs/releases.md) for asset and Action updates.
