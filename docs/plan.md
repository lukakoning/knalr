# Implementation plan

## The review we want to support

A maintainer asks an agent to simplify a callback. The agent turns one
function into six and the highest score drops. Some helpers might isolate
real decisions. Others might pass the same arguments through several layers.
A reviewer needs to see both effects, including which lines account for the
change. The same check should work on a human patch.

Keep three kinds of evidence separate.

1. **Control flow.** Show each function's score, location and individual contributions.
2. **Structure.** Flag potential indirection, duplication and changes to failure handling for review.
3. **Verification.** State what was analysed, which comparisons were possible and what remains unknown. Passing the checker says nothing about whether tests passed.

See the [research notes](research/README.md) for experiments behind these decisions.
Milestones below describe intended behavior. The [README](../README.md) lists working features.

## Progress

The local CLI, Git comparisons, CI binaries and composite GitHub Action are
implemented. Wrapper suggestions run automatically alongside complexity
scores. The [setup guide](setup.md) includes one-command workflow installation
and an optional testthat check. The first 30-commit replay with
the Rust CLI is in the [research notes](research/README.md).

The Action currently builds the locked sources at its pinned revision.
CI archives development binaries with checksums. Stable release assets and
a verified binary download path for the Action are still planned. Other
open work includes identifying pass-through parameters in functions that
also perform work, measuring ambiguity on more packages, and evaluating
review outcomes before changing enforcement defaults.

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

Proposed commands, in implementation order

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

## 2. Detect needless forwarding

Start with a small, explainable rule. Build an index of top-level definitions
and direct calls. For packages, inspect explicit exports in NAMESPACE without
loading the package. Treat ambiguous definitions, dynamic targets, methods and
unknown export patterns conservatively.

```r
process_callback <- function(client, code, state) {
  handle_callback_internal(client, code, state)
}
```

- **redundant-forwarder**. Identify a private function whose entire body is a
  direct call, optionally inside braces or `return()`. Require an unambiguous
  local target, equivalent parameter names and defaults and one unchanged
  reference per argument in the correct position. Skip self calls, `...`,
  changed names, partial matching, adapters, public APIs and dispatch methods.
  Show both definitions. A domain-specific name can justify a wrapper.
- **forwarding-chain**. Follow these direct edges with cycle detection. Collapse
  a chain into one finding and show the route. Count known call sites separately
  from references passed as values. Unresolved calls remain unknown.
- **argument-propagation**. Later, follow a formal through several direct calls
  when intermediate functions do other work but never inspect that formal.
  Stop at transformations, reassignment, unresolved bindings or possible capture.
  Evaluate noise before enabling this rule.

Keep these findings advisory. Never auto-inline. R promises, caller-sensitive
evaluation and methods can make a syntactically trivial rewrite observable.
Test a six-helper chain, a cycle, an exported wrapper with extra private options,
a default change, a named-argument mismatch and a single-use helper that validates input.

## 3. Compare the right snapshots

Read blobs using Git. Compare HEAD with the index for staged changes, the
requested base with the working tree for local review, and the merge base with
the exact pull request head in CI. Parse both sides with the same parser and
policy. A missing base, shallow history that prevents a comparison or an
unparseable file must surface as incomplete analysis.

1. Match by path, enclosing bindings and local name or method role.
2. Match unique moves or renames by normalized syntax. Keep literal values and
   operators. Avoid matching a newly added copy to an unchanged original.
3. Mark ambiguous callbacks and duplicate bindings for review. Avoid matching
   by line number alone. Show added, changed, removed and unmatched functions.
4. Only enforce a score **above** the limit that belongs to a new function or
   increased from the base. At 15, flag 15 → 16 and 25 → 26. Pass 14 → 15,
   28 → 25, unchanged legacy code and comment-only edits.
5. Explain the largest changed contribution in context. Show newly added
   helpers, forwarding chains and changes to the checking policy separately.

Replay real commits and synthetic changes. Include a staged regression repaired
only in the working tree, a rename, deleted files, a file with spaces, ambiguous
moves, a copied function and a callback extraction.

## 4. Ship it to the R community

- Test on Linux, macOS and Windows. Package versioned binaries with checksums.
  The Git-only parser dependency affects crates.io publication.
- Build a reusable GitHub Action around a pinned binary. Use read-only permissions,
  sufficient history and the base branch policy. Read pull request content as data.
  Publish annotations, a short job summary and the same JSON as the CLI.
- Start advisory. Give agents a local check after edits and compare a finished
  task against its starting snapshot, including any pre-existing user edits.
  Limit retries. Require behavioral tests independently.
- Consider a Jarl contribution, R wrapper, editor integration and notebook
  extraction after the scoring and comparison contracts settle.

## 5. Validate usefulness

Sample packages, scripts, tests and Shiny callbacks. Compare length, depth,
Jarl cyclomatic complexity and knalr at equal alert volume. Ask reviewers blinded
to scores and authorship which changes they would act on. Record ties, false
positives, review time and correctness.

Repeat related agent tasks with Air and Jarl, then with score feedback, then
with structural findings. Hold tasks, models, budget and initial commits fixed.
Measure held-out behavior and success on the next change. Track new clones,
weakened tests, suppressed warnings, broad error fallbacks and helper growth.
Try [jscpd](https://github.com/kucherenko/jscpd) and
[scilintr](https://github.com/arjunrajlaboratory/scilintr) as optional comparisons.
Only promote a rule to blocking when review outcomes justify it.
