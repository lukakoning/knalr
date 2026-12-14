"""Compare a new checker against the fixed 0.2.0 run without overwriting it."""
import csv
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def scan(exe, directory, path):
    raw = subprocess.check_output(
        [exe, "check", path, "--format", "json", "--explain"], cwd=directory
    )
    report = json.loads(raw)
    assert not report["errors"]
    return report["files"]


def index(files):
    return {
        (Path(f["path"]).as_posix(), r["at"]["line"], r["at"]["column"]): r
        for f in files for r in f["regions"] if r["name"] != "<script>"
    }


def compare(cache, exe):
    old_files = json.loads((cache / "knalr.json").read_bytes())["files"]
    new_files = scan(exe, cache / "src", ".")
    paths = {Path(f["path"]).as_posix() for f in old_files}
    assert len(paths) == 2377 and paths == {Path(f["path"]).as_posix() for f in new_files}
    old, new = index(old_files), index(new_files)
    assert len(old) == 21071, "Expected the original 0.2.0 cohort"
    for cohort in ["package", "examples", "vignettes"]:
        def select(table):
            return {k for k in table if k[0].startswith(cohort + "/")}

        before, after = select(old), select(new)
        changed = sum(old[k]["score"] != new[k]["score"] for k in before & after)
        print(cohort, "regions", len(before), "->", len(after), "rescored", changed,
              "above 15", sum(old[k]["score"] > 15 for k in before), "->",
              sum(new[k]["score"] > 15 for k in after))
    for k in sorted(old.keys() | new.keys()):
        previous, current = old.get(k, {}).get("score", 0), new.get(k, {}).get("score", 0)
        if (previous > 15) != (current > 15):
            print(k, previous, "->", current)
    for table in [old, new]:
        findings = [r for k, r in table.items() if k[0].startswith("package/") and r["score"] > 15]
        print("Tips", sum("suggestion" in r for r in findings),
              "early return", sum("early return" in r.get("suggestion", "") for r in findings))
    for package, prefix in [("ggplot2", "S7::method("), ("lme4", "setMethod(")]:
        print(package, prefix, sum(
            k[0].startswith(f"package/{package}/") and r["name"].startswith(prefix)
            for k, r in new.items()
        ))
    for files in [old_files, new_files]:
        print("Script findings", sum(r["name"] == "<script>" and r["score"] > 15
                                     for f in files for r in f["regions"]))


def probe_peaks(exe):
    regions = scan(exe, HERE, "patterns.R")[0]["regions"]
    peaks = {}
    for region in regions:
        if region["enclosing"] is None:
            current = region["name"]
            peaks[current] = region["score"]
        else:
            peaks[current] = max(peaks[current], region["score"])
    return peaks


def probes(exe):
    peaks = probe_peaks(exe)
    with (HERE / "patterns.csv").open(encoding="utf-8") as file:
        baseline = {r["case"]: int(r["peak"]) for r in csv.DictReader(file)}
    assert peaks.keys() == baseline.keys()
    for name in peaks:
        if baseline[name] != peaks[name]:
            print(name, baseline[name], "->", peaks[name])


if __name__ == "__main__":
    binary = Path(sys.argv[2]).resolve()
    probes(binary)
    compare(Path(sys.argv[1]), binary)
