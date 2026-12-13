# Cross-language comparison materials

Use the cases as small examples of what the analyzers measure. Run commands in this folder. All samples are synthetic. No external package source or credentials are included.

## Indexes

- tools.csv lists the tools and integrations with their sources and lessons.
- papers.csv lists the selected papers, settings, findings, limitations and links.
- observed.csv contains the scores from the small examples. CC means cyclomatic complexity. The R column comes from the experimental R walker. It has no production CLI or enforcement policy.

## Python scores

With uv installed, run the following in a terminal. The test deliberately sets low limits to show individual scores. Some tools will exit nonzero because the examples trigger their rules.

```sh
uvx --from complexipy==9.0.0 complexipy cases.py --plain --max-complexity-allowed 3 --suggest-refactors
uvx --from flake8==7.5.0 --with flake8-cognitive-complexity==0.1.0 flake8 --select CCR --max-cognitive-complexity=0 cases.py
uvx --from lizard==1.26.1 lizard -Ecognitive cases.py
uvx --from radon==6.0.1 radon cc -s cases.py
uvx --from ruff==0.17.7 ruff check --isolated --select C901 --config "lint.mccabe.max-complexity=0" --output-format concise cases.py
```

The Python and R files use non-missing, scalar logical inputs for the guard examples. The mixed-operator example and the error fallback test other behaviors. The helper has its own row. The three cognitive tools agreed on this small sample. Their general scoring rules can still differ.

## Git comparison

Run `python git-trial.py` with Python 3.10+, Git and uv available. It builds a separate temporary repository, records synthetic states using Git plumbing, and prints Complexipy exit codes. It does not change any existing repository. The script prints the temporary path and retains it for inspection. Expected statuses in the order printed are 1, 1, 0, 0, 0, 1, 0, 0, 0. The sixth case is a parse failure.

## R and duplication

The first command requires only R. The second requires scilintr 0.1.1 and its dependencies. The reference run used R 4.5.1 and lintr 3.2.0. The Jarl settings in this folder deliberately lower the reporting limit. Run Jarl 0.7.1 from this folder to see the cyclomatic comparison.

```sh
Rscript --vanilla pilot.R cases.R
Rscript --vanilla -e "print(scilintr::lint_file('cases.R'))"
jarl check cases.R --output-format concise
npm exec --yes --ignore-scripts --package=jscpd@5.4.3 -- jscpd --reporters console cases.R
npm exec --yes --ignore-scripts --package=jscpd@5.4.3 -- jscpd --min-lines 4 --min-tokens 24 --reporters console cases.R
```

The R pilot scores the anonymous error callback separately at zero. scilintr reports R030 at line 34. jscpd finds zero clones with the defaults and one pair at 4 lines and 24 tokens. For the larger study I ran the same two jscpd settings and a third with --min-lines 10 --min-tokens 100 on a copy of the R directory at shinyOAuthDB revision 18d085d. I ran scilintr::lint_file separately on each of its 53 R files. This directory excludes that code.

## Interpretation

These results are for the specified versions and inputs. There was no adjudication of defects, general accuracy comparison, inference of AI authorship or runtime benchmark. The companion tools were exercised independently. Running them is optional for the proposed R CLI.
