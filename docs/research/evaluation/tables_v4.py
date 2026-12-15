"""Refresh the 0.4.0 package tables without overwriting the original study."""
import csv
from pathlib import Path
import subprocess
import sys

from recheck import index, scan
from summarize import HERE, LIMITS, jarl_scores, overlaps, package_counts, write


def key(row):
    return row["path"], int(row["line"]), int(row["column"])


def tables(cache, exe):
    assert subprocess.check_output([exe, "--version"], text=True).strip() == "knalr 0.4.0"
    paths = (cache / "paths.txt").read_text(encoding="utf-8").splitlines()
    files = scan(exe, cache / "src", ".")
    assert len(paths) == 2377 and set(paths) == {Path(f["path"]).as_posix() for f in files}
    rows = {k: r for k, r in index(files).items() if k[0].startswith("package/")}
    write(cache / "by_package_v4.csv", package_counts(rows, paths))
    for limit in LIMITS:
        hits = [k for k, r in rows.items() if r["score"] > limit]
        print(limit, len(hits), "above limit in", len({k[0] for k in hits}), "files")

    # Use the same source positions as the original jarl and cyclocomp runs.
    # R's parser identifies explicit functions, excluding formula callbacks
    # and Shiny expressions that don't have a comparable function score.
    jarl = jarl_scores(cache)
    with (cache / "cyclomatic.csv").open(encoding="utf-8") as file:
        cyclo = {key(r): int(r["cyclocomp"]) for r in csv.DictReader(file)}
    functions = {
        k: dict(score=r["score"], lines=r["lines"], depth=r["max_depth"],
                jarl=jarl.get(k), cyclocomp=cyclo[k])
        for k, r in rows.items() if k in cyclo
    }
    assert all(k in functions for k, r in rows.items() if r["score"] > 15)
    print(len(rows), "scores including", len(functions), "explicit functions")
    print("At most 40 lines and above 15:", sum(
        r["lines"] <= 40 and r["score"] > 15 for r in functions.values()))
    write(cache / "overlap_v4.csv", overlaps(functions))

    # The chart reuses the 30 original reviews, not a new sample.
    with (HERE / "review.csv").open(encoding="utf-8") as file:
        for record in csv.DictReader(file):
            row = functions[key(record)]
            assert row["score"] == int(record["score"])
            assert row["jarl"] == (int(record["jarl"]) if record["jarl"] else None)


if __name__ == "__main__":
    tables(Path(sys.argv[1]), Path(sys.argv[2]).resolve())
