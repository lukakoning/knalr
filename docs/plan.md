# Implementation plan

## One question for code review

Which decisions made this change harder to follow? Give a developer or
agent the location, a clear explanation and a practical way to simplify it.
Use the same scoring policy locally and in CI.

## Progress

[knalr 0.7.0](https://github.com/lukakoning/knalr/releases/tag/v0.7.0)
checks R scripts, R Markdown and Quarto. The CLI, GitHub Action and
testthat example share [project settings](setup.md#project-settings)
for per-unit complexity limits and excluded files. The default
report highlights up to three decisions per finding. Git marks the largest
added cost. `--explain` expands the same check. `--summary` lists scores
and highlights the highest-scoring child of each unit. Length and depth
provide context. Only cognitive complexity has a limit. See the [setup guide](setup.md), [scoring rules](scoring.md)
and [research notes](research/README.md).

The development build uses [scoring version 3](research/evaluation/scoring-v3.md).
It separates additional formula callbacks, handles partially quoted code
and recognises more vector choices. Links between adjacent checks, Shiny
state accesses and table operations remain advisory. The
[settings template](../examples/knalr.example.toml) lists the optional
file filters, per-rule weights and report controls.

The original pilot explored wrapper detection. It produced one candidate
in two packages and needed a separate analysis of bindings and exports.
We removed that check to keep the tool focused on cognitive complexity.

## 1. Local analysis

Build a Rust executable named `knalr`. Read UTF-8 R source as data. Never
source a file, install the package under analysis or evaluate its configuration.
Users of a binary should need neither an R runtime nor an Air or Jarl install.

- Embed [Air 0.13.0](https://github.com/posit-dev/air/releases/tag/0.13.0) at Git revision
  `b0f95d3b6782d0bf50b0240a3d947a8973c0ab36`. Keep parser types in the analysis layer.
  Lock transitive dependencies. Check upgrades against fixtures and the R pilot.
- Discover ordinary functions, shorthand lambdas, defaults and nested callbacks.
  Keep a separate score for each closure. Give anonymous functions a source location
  and enclosing context. Track script-level control flow separately.
- Implement [the scoring contract](scoring.md). Keep a list of contributions
  and derive the total from it. Changing a threshold must never change a score.
- Accept files or directories. Make directory traversal deterministic, skip build
  and dependency trees and respect ignore files. Report unreadable files, invalid
  text and parser errors. A failure in one file should leave unaffected files visible.
- Provide text for humans and versioned JSON for editors, agents and CI. Include
  path, location, function, score, threshold, contributions and analysis errors.
  Keep machine output free of progress messages and terminal colors.

Common commands

```sh
knalr check R
knalr check R --explain
knalr check R --format json --max-complexity 15 --fail
knalr check --staged
knalr check --base origin/main
```

Default to advisory feedback. Reserve exit 0 for successful analysis under the
chosen policy, 1 for an enforced finding and 2 for incomplete analysis or invalid
usage. Errors take precedence. Test equality at the limit, invalid R, multiple
files, Unicode positions, CRLF and valid empty input. Compare actual scores
with [the shared fixtures](research/observed.csv).

## 2. Explain difficult decisions

- Give the score, function span, depth and largest contributing expressions.
  Apply the configured limit for each kind of unit.
- Handle R-specific conditions, quoted syntax and callbacks. Test realistic
  examples where two implementations express the same decision differently.
- Add support for a common R idiom when it changes where a decision belongs
  or expresses a rule knalr already scores. Reuse shared argument matching
  and check that unrelated calls and ordinary formulas keep their scores.
- Offer specific review suggestions. Leave changes and verification to the
  developer or agent. Avoid recommending extraction for its own sake.

## 3. Compare the right snapshots

Read blobs using Git. Compare HEAD with the index for staged changes, the
requested base with the working tree for local review, and the merge base with
the exact pull request head in CI. Parse both sides with the same parser and
policy. A missing base, shallow history that prevents a comparison or an
unparseable file must surface as incomplete analysis.

1. Match by path, enclosing bindings and local name or method role.
   Use call context to distinguish callbacks. Match unchanged siblings
   before retrying a broader match.
2. Match unique moves or renames by normalized syntax. Keep literal values and
   operators. Avoid matching a newly added copy to an unchanged original.
3. Mark ambiguous callbacks and duplicate bindings for review. Avoid matching
   by line number alone. Show added, changed, removed and unmatched functions.
4. Only enforce a score **above** the limit that belongs to a new function or
   increased from the base. At 15, flag 15 → 16 and 25 → 26. Pass 14 → 15,
   28 → 25, unchanged legacy code and comment-only edits.
5. Explain the largest changed contribution in context.

Replay real commits and synthetic changes. Include a staged regression repaired
only in the working tree, a rename, deleted files, a file with spaces, ambiguous
moves, a copied function and a callback extraction.

## 4. Ship it to the R community

- Test on Linux, macOS and Windows. Package versioned binaries with checksums.
  The Git-only parser dependency affects crates.io publication.
- Pin the Action revision and verify the released CLI against its embedded
  SHA-256 checksum. Use read-only permissions,
  sufficient history and the base branch policy. Read pull request content as data.
  Publish annotations, a short job summary and the same JSON as the CLI.
- Start advisory. Give agents a local check after edits and compare a finished
  task against its starting snapshot, including any pre-existing user edits.
  Limit retries. Require behavioral tests independently.

## 5. Validate usefulness

The [Git pilot](research/README.md#checking-the-v2-report) measures how many
changes trigger review and how often the Git matcher is unsure. The
[test file comparison](research/evaluation/v4.md) covers 1,477 files.

Ask independent R reviewers blinded to scores and authorship which changes
they would act on. Record ties, false positives, review time and correctness.

Measure whether feedback helps agents simplify changes while preserving
tests and behavior. Calibrate on additional packages before changing the limit.
