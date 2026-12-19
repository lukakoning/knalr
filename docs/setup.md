# Set up knalr

For most projects the GitHub Action is enough. It tells you what got harder
to read in a pull request. Run the CLI locally for faster feedback while you
edit. The optional testthat check suits packages that already meet a fixed
limit and want to keep it that way.

## Project settings

By default, all scores up to 15 pass. Set `max-complexity` in
`knalr.toml` to change that default. Use `[limits]` to give specific
units their own maximum. The scoring guide lists all seven
[`[limits]` keys](scoring.md#unit-limits) and maps each report label
to its [`[weights]` key](scoring.md#rule-weights).

```toml
max-complexity = 15
exclude = ["R/generated/", "reports/*.qmd"]

[limits]
script = 20
function = 12
callback = 8
```

This example flags a callback at 9, a function at 13 and top-level
script code at 21. The other units (`chunk`, `method`, `shiny` and
`test`) still pass at 15. A function inside a chunk uses `function`.

Upgrade the CLI and [GitHub Action](#github-pull-requests) to 0.6.0 or
newer before adding `[limits]`. Older versions reject that table.

Every setting is optional. Limits must be whole numbers of zero or more.
Put file patterns and `max-complexity` above the first table heading.
With the development build, use `include` to restrict the check to
specific files or folders. For example, to check package code and
Quarto reports while skipping generated code, use

```toml
include = ["/R/", "reports/**/*.qmd"]
exclude = ["R/generated/"]
```

Omit `include` to check every eligible file. If present it needs at least
one pattern. Either list uses gitignore patterns relative to `knalr.toml`,
without `!` exceptions. Use forward slashes on Windows too. A file must
match at least one inclusion and no exclusion. Patterns narrow the files
selected by the command, including explicit paths, stdin filenames and
Git changes. They don't bring back ignored files or expand a path argument.
A filtered scan can report zero files.

- For one file or folder, knalr looks for the nearest `knalr.toml` starting
  there and going up to the Git root. For several paths, it starts in the
  current folder. One file applies to the whole check.
- Git comparisons start in the working directory. Both versions use the
  settings committed in `--base`, or in `HEAD` for `--staged`. A pull
  request that raises the limit still has to meet the original limit.
- `--max-complexity` sets one limit for all units for that run. A high score
  only makes the command fail with `--fail`.

For an R package, `usethis::use_build_ignore("knalr.toml")` keeps the
settings out of the package tarball.

### Scoring weights

The development build accepts `[weights]`. The published 0.7.0 CLI
and Action reject this table and `include`. Use a matching build locally
and in CI before committing these settings.

Start with the [annotated settings file](../examples/knalr.example.toml).
Use the [rule weights index](scoring.md#rule-weights) to look up a
contribution such as `&&` or `if_else`. This example keeps the
function limit at 15, raises the cost of `for` loops and recursion,
and removes the nesting surcharge for `dplyr::if_else()`.

```toml
[limits]
function = 15
callback = 8

[weights]
nesting = 1
for = 2
if-else = { base = 1, nesting = 0 }
recursion = 3
```

In `for (x in xs) if (x) use(x)`, the loop now costs 2. The inner
`if` still costs 1 plus 1 for nesting, giving 4 in total. The
`if-else` entry applies to dplyr's `if_else()`. The keys `ifelse` and
`else-if` control base R's `ifelse()` and an `else if` branch respectively.

- Use integers from 0 to 65,535. A positive integer sets a rule's base
  points. A depth-sensitive rule adds `nesting × depth`, with both
  base and nesting defaulting to 1. Set `nesting = 0` to remove that
  extra cost across the project. An explicit `{ base, nesting }` pair
  on a rule takes precedence over the shared rate.
- The integer `0` removes the entire charge for that rule. Its body
  still encloses other decisions. To charge only the nesting portion,
  use `{ base = 0, nesting = 1 }`. Fixed rules take an integer only.
- Weights apply to existing contributions. A flat case table, a guard
  exit or a Shiny state observation stays free. Read the
  [worked example](scoring.md#from-a-report-to-knalrtoml) to see how
  a weight and a limit work together.
- `--max-complexity` overrides limits and leaves weights intact. Both
  Git snapshots use the base weights. JSON includes the configured
  overrides in `weights`. Compare scores using the same scoring version
  and weights. Recheck the whole project when changing either.

In the [package comparison](research/evaluation/scoring-v3.md#checking-project-weights),
setting just `nesting = 0` reduced the number of bodies above 15 from
498 to 336. To adjust review volume while keeping scores comparable
across projects, change `[limits]` first.

### Report settings

The development build also accepts `[report]`. Use these settings to
keep a short CI report focused on a single change and omit refactoring tips.

```toml
[report]
highlights = 1
suggestions = false
```

`highlights` is a positive integer and defaults to 3. It limits the
number of contributions per unit in short text and JSON reports. Git
still prioritises the largest new cost. `--explain` shows all contributions
and `--summary` omits their details. `suggestions` defaults to true.
Turning it off removes the tip and its location. Neither option changes
scores, observations, limits or exit codes.

## GitHub pull requests

In the R console at the root of your GitHub project, run

```r
# If needed, install.packages("usethis")
usethis::use_github_action(
  url = "https://github.com/lukakoning/knalr/blob/main/examples/knalr.yaml"
)
```

[usethis](https://usethis.r-lib.org/reference/use_github_action.html) writes
`.github/workflows/knalr.yaml`. Review the changes, commit the workflow and
push it. You can also copy [the workflow](../examples/knalr.yaml) yourself.
It works for scripts and packages. No local knalr installation is needed.
To update an existing workflow, copy the `uses: lukakoning/knalr@…` line
from the [current example](../examples/knalr.yaml). The Action gets the
new CLI's checksums after the CLI release is tagged. Keep the example's
commit ID. The CLI tag `v0.7.0` still embeds CLI 0.6.0 in the Action and uv
installer because the release checksums were added in a later commit.
Use the example SHA for the Action. Remove any `max-complexity: '15'` line if you want the
limit to come from `knalr.toml`.

Open a pull request and look for **Check R complexity** under **Checks**.
The summary lists new findings. Annotations point to the source lines.
The workflow also uploads a `knalr-report` artifact containing the JSON report.

To change the policy, edit the workflow's `with` settings.

| Setting | Default | What it does |
| --- | --- | --- |
| `max-complexity` | Base branch's `knalr.toml` or 15 | Override all unit limits for this run. |
| `fail` | `'false'` | Set to `'true'` to make the check fail for these scores. |
| `working-directory` | `'.'` | Set a subfolder when a repository contains several projects. |
| `artifact-name` | `knalr-report` | Choose distinct names for multiple checks in one workflow run. |

If knalr cannot parse a changed file or find the revisions to compare, the
check fails even in advisory mode. Keep `fetch-depth: 0` so Git has the
history it needs. The workflow pins the Action to a commit. On the Ubuntu
runner it downloads the released CLI with curl and checks its SHA-256
against the hash in that commit before running it. Python 3 formats the
results. Only read access to repository contents is needed.

For other events supply both `base` and `head`. The Action exposes
`regressions` (the count) and `report` (the JSON file path) as step outputs.
See [action.yml](../action.yml) for the interface.

## Run locally

Choose one installer. Each downloads the same knalr 0.7.0 executable for your
system and checks its SHA-256 checksum. You don't need administrator rights.

After verifying knalr, the R, PowerShell and shell installers try to add
the installation folder to your PATH. To skip permanent changes, set
`KNALR_NO_MODIFY_PATH=1` before installing. In R, that's
`Sys.setenv(KNALR_NO_MODIFY_PATH = "1")`.

### Windows

Run the [PowerShell installer](../install.ps1) in PowerShell.

```powershell
Invoke-RestMethod https://raw.githubusercontent.com/lukakoning/knalr/main/install.ps1 | Invoke-Expression
```

You can run `knalr check .` in the same window. The installer also adds
the folder to your Windows user PATH. Restart other terminals and editors
to pick up the change. If they still can't find knalr, sign out and back in.

### Linux and macOS

Run the [shell installer](../install.sh) in Bash, zsh or sh.

```sh
curl -fsSL https://raw.githubusercontent.com/lukakoning/knalr/main/install.sh | sh
```

Open a new terminal or run the `export` command the installer prints
to use knalr in the current one. The installer checks `$SHELL` to
choose your startup file.

| Shell | Where the installer adds knalr |
| --- | --- |
| Bash | `~/.bashrc` and the first existing file among `~/.bash_profile`, `~/.bash_login` and `~/.profile` (defaults to `~/.profile`) |
| zsh | `~/.zshrc`, or `$ZDOTDIR/.zshrc` if set |
| sh or dash | `~/.profile` |

For other shells, add the folder printed by the installer to PATH
in your shell's startup file.

### uv

If you use [uv](https://docs.astral.sh/uv/guides/tools/), install from GitHub
with Git on your PATH.

```sh
uv tool install git+https://github.com/lukakoning/knalr
```

This installs the same standalone executable in uv's tool directory. You
don't need Rust. If uv warns that the directory is missing from PATH,
run `uv tool update-shell` and reopen your terminal. To remove knalr,
run `uv tool uninstall knalr`.

### R console

You can also install knalr directly from R.

```r
source("https://raw.githubusercontent.com/lukakoning/knalr/main/install.R")
```

The [R installer](../install.R) uses base R on R 4.5 or newer. On older versions, run
`install.packages("digest")` first. Try it in the same R session.

```r
system("knalr check .")
system("knalr check R --explain")
```

knalr is available in the current R session. On Windows, the R installer
also updates your user PATH through PowerShell. On Linux and macOS, it
adds a line to `~/.Renviron` for future R sessions. A project with its
own `.Renviron` can override that file. For terminal access on Linux or
macOS, run the [shell installer](#linux-and-macos) too. It reuses the
verified executable.

### Installation folders

The R and shell installers use these folders by default.

| System | Installation folder |
| --- | --- |
| Windows x86-64 | `%LOCALAPPDATA%\knalr\bin` |
| macOS on Apple silicon | `~/.local/bin` |
| Linux x86-64 with glibc 2.34 or newer | `~/.local/bin` |

If the installer can't save the PATH change, add the folder it prints
to your user PATH manually. Check with `knalr --version` in a new terminal
or `Sys.which("knalr")` in a new R session.

To choose a different folder, set
`Sys.setenv(KNALR_INSTALL_DIR = "path/to/bin")` before running the R installer. Both shell
installers also respect the `KNALR_INSTALL_DIR` environment variable.
Rerunning an installer upgrades a verified 0.6.0 binary. For an older
version or a different executable, move it first or choose another
folder. You can also
[download a binary and checksums](https://github.com/lukakoning/knalr/releases/tag/v0.7.0)
without R. Rename it to `knalr.exe` on Windows or `knalr` elsewhere and run
`chmod +x knalr` on macOS or Linux.

For other systems, build from source with Git and Rust 1.94 or newer.

```sh
cargo install --locked --git https://github.com/lukakoning/knalr.git --tag v0.7.0 knalr
```

### Development version

To try changes on `main`, use Git and Rust 1.94 or newer. From a checkout
of this repository, run

```sh
cargo run --locked -- check path/to/report.qmd --explain
```

## Optional testthat check

Use this only if you want to test the **whole package** against a limit,
including unchanged functions. A package that already has functions over
15 can start with the GitHub Action alone.

With knalr on PATH and testthat set up, run this once from the package root.

```r
usethis::use_github_file(
  "lukakoning/knalr",
  "examples/test-knalr.R",
  save_as = "tests/testthat/test-knalr.R"
)
devtools::test(filter = "knalr")
```

If your package doesn't have `tests/testthat/` yet, run
`usethis::use_testthat()` first. The [test file](../examples/test-knalr.R)
runs `knalr check R --fail` with the [project settings](#project-settings).
It skips on CRAN and when the executable or sources are unavailable.
A skipped test gives no assurance that the code passed. Keep ordinary
tests for your actual R results.

## Command reference

| Command | What it checks |
| --- | --- |
| `knalr check .` | All R files under the current folder |
| `knalr check analysis.R` | One file |
| `knalr check --stdin-filename analysis.qmd` | UTF-8 read from standard input using the supplied path for settings, exclusions and document coordinates. Its directory must exist. |
| `knalr check R tests` | Both folders |
| `knalr check --base HEAD` | Local changes since the last commit, including new files Git would add |
| `knalr check --staged` | The Git index compared with HEAD, ignoring later unstaged edits |
| `knalr check --base origin/main --head HEAD` | Committed changes since the two branches diverged |

Use `--summary` for one line per unit including score, effective limit,
depth, lines, prepared table branches and a summary of direct children. JSON includes `children`
when present. Summary mode keeps scores and contribution counts but
empties the contribution arrays. Git summaries include unchanged units
in changed files. Children never add to the parent score.

### Optional review notes

In the development build, `knalr check . --advisories` includes the usual
findings and a selection of passing units. A note can point out interactions
even in a unit scoring zero. For example, these checks can each change
what the next one reads.

```r
normalise <- function(x) {
  if (is.null(x)) x <- 0L
  if (is.integer(x)) x <- as.numeric(x)
  if (is.numeric(x)) x <- scale(x)
  x
}
```

The function scores 3. The note links the three tests of `x` on lines
2, 3 and 4. The names can also change along the way.

```r
if (missing) amount <- 0
if (amount == 0) fee <- 0
if (fee > 0) charge(fee)
```

The note reads `1:1 -> 2:1 (amount) -> 3:1 (fee)`. Each name is read
at that test and may have changed in the previous one. These links
describe possible dependencies. They don't establish which branches run.

| JSON `advisories[].kind` | When a note appears |
| --- | --- |
| `dependent_tests` | At least three consecutive [linked tests](scoring.md#nested-conditions-and-early-returns) of one name. Only the first longest chain per name is shown. |
| `dependency_chain` | At least three consecutive linked tests with no single name connecting all of them. The first longest such chain per unit lists each link's `from`, `to` and `names`. It includes any shorter single-name runs within it. |
| `shared_writers` | At least two units write the same [Shiny value](scoring.md#shiny). |
| `covered_cases` | An earlier [case condition](scoring.md#case_when) covers a later row. A file check gives the total and the first pair of locations. Test bodies often exercise invalid inputs deliberately, so these rows only appear in the expanded reports for tests. |
| `decision_depth` | The deepest decision reaches level 4 or more. |
| `data_depth` | [Table preparation](scoring.md#successive-and-nested-joins) reaches depth 2 or more. |
| `join_aggregate` | A [join feeds a count or summary](scoring.md#aggregating-after-a-join) that can count a row more than once. The note shows the first such link per unit, outside test bodies. Git reports the first introduction of this pattern in a unit. |

`knalr check --staged --advisories` and `--base` show notes on added
units and increases in depth, covered row count, longest single-name or
mixed chain length, or writer count per name. A line shift or an edit that
leaves those measures unchanged adds no note. A function already over its
limit can gain a note even when its score stays the same or falls. The
usual regressions and ambiguous matches still appear. In JSON, look for
`advisories` on the region or
the Git change's `after` region. Notes never increase `above_limit` or
`regressions` and cannot fail `--fail`. Use `--advisories`, `--summary`
or `--explain` one at a time.

When the covered row count grows, Git highlights the first newly covered
condition it can identify. Matching ignores whitespace, comments and changes
to the result. If the increase could come from indistinguishable duplicates
or rewritten conditions, the note gives only the count. JSON then omits both
`at` and `related_at`. Use `--explain` to see every covered row.

### Other check options

Combine a command with `--explain` to see every score, `--max-complexity 10`
to change the limit, `--fail` to enforce it, or `--format json` for an editor,
agent or CI job. Both formats show findings and a summary by default.

Directory scans include `.R`, `.Rmd` and `.qmd` files regardless of the
case of the extension. They respect local ignore files and skip
hidden entries, symlinks, `renv`, `packrat`, `node_modules` and `target`.
Git comparisons use Git's file selection. No changed R files is a valid
comparison. A local scan with no source files reports an input error.
If `knalr.toml` excludes every source file, the check passes with zero
files scored.

Long pipes use a larger parser stack. A single R file or chunk with more
than 32,768 occurrences of `|>` and `%>%` combined returns an input error.
The preliminary count includes comments and string literals.

Git matching uses file, enclosing scope and name or callback role. Unique
bodies can identify moves. Renaming and editing a function at once can
look like a removal and an addition. Uncertain matches appear for review
and never block. A passing unit moved into a stricter unit category
can newly exceed its limit even at the same score. This is a regression,
marked by `newly_over_unit_limit` in JSON.

Exit status **0** means the selected policy passed, **1** means an enforced
score exceeded the limit and **2** means incomplete analysis or invalid
usage. Errors take precedence.

If an edit repairs invalid R in the base, the comparison still exits 2.
In that case `changes` stays empty. knalr 0.7.0 shows any over-limit
units from successfully parsed head files separately in `head_findings`.
These are unverified against the base. Run a file check on the repaired
tree for a complete inventory.

## Review an agent's edits

Suppose you want to add the `stores` argument to
[`read_sales()`](../README.md#example).
Before the agent starts, record the output of `git rev-parse HEAD` and
`knalr check --base HEAD`. If you already have local changes, save the
starting diff and note untracked files too.

After the edit, run `knalr check --base START` with that commit ID in place
of `START`. This includes any intermediate commits the agent made. For the
monthly sales example, the report starts with these lines.

```text
sales.R:1:15  read_sales  [Increased]
  Cognitive complexity 12 -> 16 exceeds the limit of 15  (22 lines, depth 4)
  7 base points + 9 nesting points = 16
   6 | if ("store" %in% names(x)) {
     | ^^ +3  if inside if at 4:5
   7 |   if (!is.null(stores)) {
     |   ^^ +4  if inside if at 6:7  [unmatched]
```

The new filter brings the score above 15. After the rewrite with `next`,
the score is 9 and the finding disappears. Check that omitting `stores`
still imports all stores and that missing files still give a warning.

When other edits share the same function, use the diff to tell whose
changes caused the increase. knalr compares snapshots and cannot assign
authorship.

knalr 0.6.0 marks the largest unmatched contribution
with `[unmatched]` (formerly `[new]`). An edited line can also be
unmatched. If an unchanged line moves deeper, `+4 [was +3]` means its
cost increased by one. knalr matches unique, unclipped lines within a
region and ignores leading indentation.

You can add the following instructions to your project's `AGENTS.md`.

```markdown
Before editing R code, record `git rev-parse HEAD` and run `knalr check --base HEAD`.
Note existing edits and leave the user's work alone.
Before committing, run `knalr check --base <starting-commit>`.
For each new finding you caused, explain which decision added the most to
the score. Try one simpler version if it makes the code easier to follow.
Run the relevant tests and check again. Report remaining findings and errors.
```

## JSON for coding agents

Run `knalr check R --format json` or `knalr check --base HEAD --format json`.
See the [JSON schema](report.schema.json) and development
sample reports for a [finding](reports/finding.json), [increase](reports/increase.json),
[ambiguous match](reports/ambiguous.json) and [parser error](reports/error.json).
In schema **2**, read `errors` first. knalr 0.7.0 reports
`cli_version` and `scoring_version` separately. Version 0.7.0 uses scoring
version 2. The development build uses scoring version 3. Recheck both
revisions with the same binary when comparing scores. A usage error in JSON mode returns
exit 2 with a short envelope and `errors[0].kind = "usage"`. File errors
carry a path, position when available, and message. Comparison errors
are strings. Check for empty stdout when invoking older versions or
handling a process failure. The default report omits passing
functions. Use `--explain` for the full list and all contributions in
source order, including unchanged functions in changed files.

- For files, read `files_scored`, `above_limit` and `files[].regions[]`.
- `chunks` (or `base_chunks` and `head_chunks` in Git) counts recognised,
  closed R fences. `selected` includes those with an `uncertain` dynamic
  eval option. `skipped` counts literal opt-outs even in documents with
  zero selected chunks. These counts describe extraction before parsing.
  They cannot tell whether a renderer ran the chunk or found other fences.
- For Git, read `base`, `head`, `regressions` and `changes[]`. Each change
  includes `before` and `after` where available. Only `regression: true`
  can fail the limit. Ambiguous matches are for review.
- Each region's [`unit`](scoring.md#unit-limits) is its exact key in
  the optional `limits` table. Fall back to `max_complexity` if absent.
  Use the [rule weights index](scoring.md#rule-weights) to map
  `contributions[].kind` to a key in the optional `weights` table.
- A region has `name`, `at` (one-based line and column), `score`, `lines`,
  `max_depth` and `contribution_count`. A finding may include a `suggestion`
  when the source supports a specific change. In scoring version 3,
  `suggestion_at` identifies the highlighted contribution it concerns.
  `parent_at` locates the
  enclosing decision. For piped blocks `at` locates the registration and
  optional `span_start` gives the earlier start used by `lines`.
  `callback` and `enclosing_name` help identify callbacks.
  By default `contributions` contains up to three highlights. Git starts
  with `largest_new_contribution` when available. knalr 0.6.0
  includes `previous_points` for matched contributions whose cost changed
  in an increased score. These are ranked by the increase. Other unmatched
  contributions are ranked by their full cost. Use the reported score
  for the total. The highlights may account for only part of it.
- knalr 0.6.0 also reports `transformation_branches`
  and `transformation_depth` for each region. These describe
  [table inputs to joins and binds](scoring.md#pipes-and-data-transformations).
  They can be zero. Both `--summary` and `--explain` include zero-point
  scripts and chunks with observations, including in Git comparisons.
  Only cognitive complexity affects the limit. Git matches scored units
  first, so an advisory chunk cannot hide a regression in another chunk.
- In expanded reports, `observations[].related_at` can link a test to an
  earlier assignment branch, a join to its second input or a reactive read
  to its declaration. In scoring version 3, `shared_state` lists the units
  that write and read a Shiny value with multiple writers.

The terminal shows up to 100 characters of a source line. JSON omits these
excerpts. As with other diagnostics, paths, function names and parser
messages can still contain text from the project. Clients that previously
read all regions from schema 1 should add `--explain`. The forwarding
check and its JSON fields have been removed.
