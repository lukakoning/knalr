"""Join the three static analyses. Keep generated source-level data local."""
import csv
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
LIMITS = [10, 12, 15, 18, 20, 25]
BANDS = [(8, 12), (13, 15), (16, 20), (21, 30), (31, 50)]


def write(path, rows):
    with path.open("w", encoding="utf-8", newline="") as out:
        writer = csv.DictWriter(out, list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def jarl_scores(root):
    # Jarl 0.7.1 has a minimum threshold of one. No diagnostic is not
    # a measurement of one. Keep it missing, even for simple functions.
    scores, sources = {}, {}
    for d in json.loads((root / "jarl.json").read_bytes())["diagnostics"]:
        path = Path(d["filename"]).as_posix()
        if path not in sources:
            sources[path] = (root / "src" / path).read_bytes()
        # Prefer the byte range. Two files start with a blank line and the
        # displayed column in Jarl's JSON is off by one on the next line.
        prefix = sources[path][:d["range"][0]]
        line = prefix.count(b"\n") + 1
        col = len(prefix.rsplit(b"\n", 1)[-1].decode("utf-8")) + 1
        key = path, line, col
        assert key not in scores
        scores[key] = int(re.search(r"complexity of (\d+)", d["message"]["body"])[1])
    return scores


def collect(root):
    jarl = jarl_scores(root)
    with (root / "cyclomatic.csv").open(encoding="utf-8") as file:
        cyclo = {(r["path"], int(r["line"]), int(r["column"])): int(r["cyclocomp"])
                 for r in csv.DictReader(file)}
    rows, scripts = {}, []
    files = json.loads((root / "knalr.json").read_bytes())["files"]
    for file in files:
        path = Path(file["path"]).as_posix()
        for region in file["regions"]:
            line, col = region["at"]["line"], region["at"]["column"]
            key = path, line, col
            score = region["score"]
            assert score == sum(p["points"] for p in region["contributions"])
            if region["name"] == "<script>":
                scripts.append(dict(path=path, score=score))
                continue
            assert key not in rows
            rows[key] = dict(path=path, line=line, column=col, name=region["name"],
                             nested=int(region["enclosing"] is not None),
                             lines=region["lines"], depth=region["max_depth"],
                             score=score, jarl=jarl.get(key), cyclocomp=cyclo[key])
    print("Other definitions outside knalr", len(jarl.keys() - rows.keys()),
          "Jarl diagnostics and", len(cyclo.keys() - rows.keys()), "R definitions")
    write(root / "functions.csv", list(rows.values()))
    if scripts:
        write(root / "scripts.csv", scripts)
    for group in ("package", "examples", "vignettes"):
        selected = [r for (path, _, _), r in rows.items() if path.startswith(group + "/")]
        if not selected:
            continue
        print(group, sum(f["path"].startswith(group) for f in files), "files",
              len(selected), "functions,", sum(r["nested"] for r in selected), "nested,",
              sum(r["nested"] and r["score"] > 15 for r in selected), "nested above 15")
        print("script findings", [r for r in scripts if r["path"].startswith(group + "/")
                                  and r["score"] > 15])
    return rows


def sample_id(key):
    return hashlib.sha256("|".join(map(str, key)).encode()).hexdigest()


def review_sample(rows):
    sample = []
    for low, high in BANDS:
        eligible = [k for k, r in rows.items() if low <= r["score"] <= high]
        sample.extend(sorted(eligible, key=sample_id)[:6])
    return sorted(sample, key=lambda k: sample_id(k)[16:])


def overlaps(rows):
    target = {key for key, r in rows.items() if r["score"] > 15}
    result = []
    for field in ("jarl", "cyclocomp", "lines", "depth"):
        known = {k: row[field] for k, row in rows.items() if row[field] is not None}
        ranked = sorted(known, key=lambda k: (-known[k], k))
        selected = set(ranked[:len(target)])
        cut = known[ranked[len(target)-1]]
        above = {k for k in known if known[k] > cut}
        tied = {k for k in known if known[k] == cut}
        slots = len(target) - len(above)
        base = len(above & target)
        result.append(dict(measure=field, available=len(known), selected=len(selected),
                           cutoff=cut, tied=len(tied), common=len(target & selected),
                           min_common=base + max(0, slots - len(tied - target)),
                           max_common=base + min(slots, len(tied & target))))
    return result


def package_counts(rows, files):
    counts = Counter(p.split("/")[1] for p in files if p.startswith("package/"))
    summary = []
    for package in sorted(counts):
        group = [r for k, r in rows.items() if k[0].split("/")[1] == package]
        counts_by_limit = {f"above_{t}": sum(r["score"] > t for r in group) for t in LIMITS}
        summary.append(dict(package=package, files=counts[package], functions=len(group),
                            **counts_by_limit))
    return summary


def summarize(root):
    all_rows = collect(root)
    rows = {k: r for k, r in all_rows.items() if k[0].startswith("package/")}
    files = (root / "paths.txt").read_text(encoding="utf-8").splitlines()
    write(root / "by_package.csv", package_counts(rows, files))
    write(root / "overlap.csv", overlaps(rows))
    with (HERE / "review.csv").open(encoding="utf-8") as file:
        labels = list(csv.DictReader(file))
    keys = [(r["path"], int(r["line"]), int(r["column"])) for r in labels]
    assert keys == review_sample(rows)
    reviewed = [dict(rows[k], judgment=label["judgment"], reason=label["reason"])
                for k, label in zip(keys, labels)]
    write(root / "review_scores.csv", reviewed)
    for t in LIMITS:
        alerts = [r for r in rows.values() if r["score"] > t]
        print(t, len(alerts), "functions,", len({r["path"] for r in alerts}), "files,",
              Counter(label["judgment"] for k, label in zip(keys, labels) if rows[k]["score"] > t))
    print("All judgments", Counter(r["judgment"] for r in labels))
    print("Short findings", sum(r["score"] > 15 and r["lines"] <= 40 for r in rows.values()))
    print("Long passes", sum(r["score"] <= 15 and r["lines"] >= 100 for r in rows.values()))
    print("Over-limit copied files", sum(
        r["score"] > 15 and Path(r["path"]).name.startswith(("import-standalone-", "staticimports."))
        for r in rows.values()
    ))
    findings = [r for f in json.loads((root / "knalr.json").read_bytes())["files"]
                if f["path"].startswith("package") for r in f["regions"]
                if r["name"] != "<script>" and r["score"] > 15]
    print("Suggestions", Counter(r.get("suggestion") for r in findings))
    print("Single handler with sharing tip", sum(
        r.get("suggestion", "").startswith("Check whether handlers share")
        and sum(p["kind"] == "handler" for p in r["contributions"]) == 1 for r in findings
    ))


if __name__ == "__main__":
    summarize(Path(sys.argv[1]))
