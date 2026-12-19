# Reader study protocol

The [corpus comparison](scoring-v3.md) measures checker behaviour. We still
need independent readers to learn which changes help them predict R code.
This workflow prepares candidates and records responses. It has only been
tested with synthetic ratings.

## Prepare a sample

Run [the audit](reproduce.md#compare-the-development-build-with-070) and
keep the matching `jarl.json` and `cyclomatic.csv` in the same cache.
From the repository root, choose a new output directory.

```sh
python -B docs/research/evaluation/study.py target/reader-study --prepare target/eval
```

The default seed is 2026. A hash of project and seed reserves roughly
one third of projects for evaluation. Within each split, the script
selects up to three examples from different projects per group. It looks
for units of 4–60 lines near 15, disagreements with jarl at equal alert
volume, zero scores, Shiny, table operations, adjacent dependent tests,
tests, available notebooks and random controls. One notebook group
specifically samples zero-point chunks with joins, grouping or updates.
Use a scoring v3 audit for these groups. Its expanded report includes
the same chunks as `--summary`.

Two more groups sample whole package bodies longer than 60 lines,
one above the limit and one at or below it. Only 134 of 498 package
findings in the v3 run fit the original length range. A separate group
includes units of four or more lines that declare shared Shiny state
with multiple writers. The smaller pools get first choice. The sample
excludes repeated files and whitespace-normalised copies. Review the
remaining cases for near duplicates. Some groups can be short or absent.
The table group uses syntax as a proxy for data work. Collect independent
analysis and ETL projects before generalising to those workflows.

Keep `key.csv` private. It contains project names, scoring data and splits.
The `packet` directory uses opaque identifiers and includes an empty
response sheet. Code is copied locally from the selected projects by
physical lines. Inspect excerpts for incomplete context, names, attribution
and comments before any use with people. Keep the source in the local
cache and respect its original terms.

## Conduct a trial

1. Have an R developer unfamiliar with the scores write one concrete
   prediction task and an answer key per case. Provide inputs, relevant
   context and the expected value, warning, error or state change. Check
   the answer independently. Exclude cases that need unavailable context.
   For a long body, ask about one outcome and keep the full code available.
   For example, ask which rows remain after a join or which selection a
   plot shows after a sequence of events. Pair similar-length cases with
   the same score when testing whether an observation helps. Include
   routine uses as well as cases where the earlier decision changes the
   answer. Freeze exclusions and the scoring rubric before collecting ratings.
2. Pilot instructions on the pilot projects only. Randomise the order of
   cases. Use prediction accuracy as the primary outcome. For a separate
   experiment on source references, assign each reader to
   one arm per case. Show identical code and inputs with or without the
   relevant line reference. Hide scores, thresholds, tool names and authors. Use
   different readers for repeated presentations of the same case.
3. Collect several independent ratings per case and arm. Record a
   pseudonymous reviewer ID, explanation (0 or 1), answer, elapsed seconds,
   confidence (1–5) and whether the reader would request simplification
   (0 or 1). Grade answers blind to arm and score. Resolve disagreements
   between graders and add a `correct` column (0 or 1) to the combined CSV.
4. For refactors, check the answer key again after the edit, including NA,
   warnings and relevant side effects. Log false blocks, missed regressions
   and uncertain matches separately from the reader outcomes.

## Analyse the responses

```sh
python -B docs/research/evaluation/study.py target/reader-study --summarize target/ratings.csv
```

The script rejects duplicate reviewer/case pairs and invalid ratings.
`results.csv` shows per-case results for each arm. The terminal summarises
cases with at least two ratings per arm by split and unit. It averages
case-level correctness, median time, confidence, simplification votes
and the fraction of cases with split votes. Compare the same cases across
arms before drawing conclusions about explanations.

The final comparison uses held-out cases without explanations. For each
measure and outcome, it uses cases with both measurements and an observed
outcome, then selects as many as knalr flags at 15. Each case gets equal weight.
The reported difference is the mean for knalr's selections minus the mean
for the other measure's selections.

- `error_rate` is the primary outcome. A positive difference means readers
  more often predicted the wrong result in the cases knalr selected.
- `correct_seconds` uses each case's median time for correct answers.
  When nobody answered correctly, only this comparison excludes the case.
  The resulting selection can differ from the primary comparison.
- `simplify` measures how often readers requested simplification.

Ties use case ID. The leave-one-project-out
range shows sensitivity to individual projects. It is not a confidence
interval. Rare indicators may have many ties. Treat count-based rankings
as exploratory and check accuracy and time as well as votes. Do not tune
the default limit on the held-out cases.
