"""Prepare blinded review candidates and summarise independently scored responses."""
import argparse
from collections import Counter, defaultdict
import csv
import hashlib
import json
import math
from pathlib import Path
from statistics import mean, median
import tempfile

from compare_v4 import extract_tests
from summarize import jarl_scores, write


def digest(*values):
    return hashlib.sha256(json.dumps(values).encode()).hexdigest()


def candidates(cache, cohort, source, seed):
    data = json.loads((cache / f"audit-{cohort}.json").read_bytes())
    for file in data["files"]:
        path = Path(file["path"])
        project = path.parts[int(cohort == "src")]
        split = "held_out" if int(digest(seed, project), 16) % 3 == 0 else "pilot"
        lines = (source / path).read_text(encoding="utf-8-sig").splitlines()
        for r in file["regions"]:
            if r["lines"] < 4:
                continue
            start = r.get("span_start", r["at"])["line"] - 1
            snippet = "\n".join(lines[start:start+r["lines"]])
            key = path.as_posix(), r["at"]["line"], r["at"]["column"]
            signals = Counter(o["kind"] for o in r.get("observations", []))
            case = digest(seed, cohort, key, snippet)[:12]
            yield dict(case=case, project=project, split=split, cohort=cohort,
                       path=key[0], line=key[1], column=key[2], unit=r["unit"],
                       knalr=r["score"], depth=r["max_depth"], lines=r["lines"],
                       children=r.get("children", {}).get("count", 0),
                       interactions=sum(signals[k] for k in (
                           "reactive read", "reactive write", "reactive trigger", "input read",
                           "input update", "isolated input read", "isolated reactive read")),
                       shared=len(r.get("shared_state", [])),
                       dependencies=signals["dependent test"],
                       context=sum(signals[k] for k in (
                           "join", "grouping", "local grouping", "in-place update")),
                       overlap=signals["covered threshold"] + signals["covered row"],
                       handlers=signals["handler reference"] + signals["inline handler"],
                       snippet=snippet)


def prepare(cache, folder, seed, per_group):
    # Compare rankings at equal alert volume in the full package cohort.
    jarl = jarl_scores(cache)
    with (cache / "cyclomatic.csv").open(encoding="utf-8") as file:
        cyclo = {(r["path"], int(r["line"]), int(r["column"])): int(r["cyclocomp"])
                 for r in csv.DictReader(file)}
    package = {k for k in cyclo if k[0].startswith("package/")}
    data = json.loads((cache / "audit-src.json").read_bytes())
    n = sum(r["score"] > 15 for f in data["files"] if Path(f["path"]).parts[0] == "package"
            for r in f["regions"] if r["unit"] != "script")
    top = set(sorted(package & jarl.keys(), key=lambda k: (-jarl[k], k))[:n])
    pool = list(candidates(cache, "src", cache / "src", seed))
    if (cache / "audit-notebooks.json").exists():
        pool.extend(candidates(cache, "notebooks", cache / "notebooks", seed))
    with tempfile.TemporaryDirectory() as tmp:
        extract_tests(cache, Path(tmp))
        pool.extend(candidates(cache, "tests", Path(tmp), seed))

    groups = defaultdict(list)
    for row in sorted(pool, key=lambda r: r["case"]):
        k = (row["path"], row["line"], row["column"])
        matched = row["cohort"] == "src" and row["unit"] != "script" and k in cyclo
        row.update(cyclocomp=cyclo[k] if matched else None, jarl=jarl.get(k) if matched else None)
        def add(group):
            groups[row["split"], group].append(row)
        if row["shared"]:
            add("shared_state")
        # Keep the original groups comparable in length. Sample whole longer
        # package bodies separately on both sides of the limit.
        if row["lines"] > 60:
            if row["cohort"] == "src" and k[0].startswith("package/") and row["unit"] != "script":
                add("long_flagged" if row["knalr"] > 15 else "long_passing")
            continue
        if row["dependencies"]:
            add("dependent")
        if matched and k in package and k in jarl and (k in top) != (row["knalr"] > 15):
            add("jarl_only" if k in top else "knalr_only")
        if row["cohort"] == "notebooks":
            add("notebook")
            if row["unit"] == "chunk" and row["knalr"] == 0 and row["context"]:
                add("advisory_chunk")
        if row["unit"] in ("shiny", "test"):
            add(row["unit"])
        if row["context"]:
            add("table")
        if 13 <= row["knalr"] <= 17:
            add("near_limit")
        if row["knalr"] == 0:
            add("zero")
        add("control")

    packet = folder / "packet"
    folder.mkdir(parents=True, exist_ok=False)
    packet.mkdir()
    used_files, copies, selected = set(), set(), []
    for group in sorted(groups, key=lambda g: len(groups[g])):
        projects = set()
        for row in groups[group]:
            file = row["cohort"], row["path"]
            if row["project"] in projects or file in used_files:
                continue
            key = digest(" ".join(row["snippet"].split()))
            if key in copies:
                continue
            used_files.add(file)
            copies.add(key)
            projects.add(row["project"])
            row = row.copy()
            code = row.pop("snippet")
            (packet / (row["case"] + ".R")).write_text(code + "\n", encoding="utf-8")
            selected.append(dict(group=group[1], **row))
            if len(projects) == per_group:
                break
    write(folder / "key.csv", selected)
    write(packet / "responses.csv", [dict(case=k["case"], reviewer="", explanation="",
          answer="", seconds="", confidence="", simplify="") for k in sorted(selected, key=lambda x: x["case"])])
    print("Selected", len(selected), "cases", Counter(k["split"] for k in selected))
    print(Counter(k["group"] for k in selected))


def ratings(folder, file):
    with (folder / "key.csv").open(encoding="utf-8") as src:
        key = {r["case"]: r for r in csv.DictReader(src)}
    seen, groups = set(), defaultdict(list)
    with file.open(encoding="utf-8-sig") as src:
        for r in csv.DictReader(src):
            pair = r["reviewer"].strip(), r["case"]
            seconds = float(r["seconds"])
            if (pair in seen or not pair[0] or pair[1] not in key or not r["answer"].strip()
                    or not math.isfinite(seconds) or seconds <= 0 or r["confidence"] not in ("1", "2", "3", "4", "5")
                    or any(r[k] not in ("0", "1") for k in ("explanation", "correct", "simplify"))):
                raise ValueError(f"Invalid or duplicate rating for {pair}")
            seen.add(pair)
            groups[pair[1], r["explanation"]].append(r)
    for (case, arm), rows in groups.items():
        votes = sum(int(r["simplify"]) for r in rows)
        correct_times = [float(r["seconds"]) for r in rows if r["correct"] == "1"]
        yield dict(**key[case], explanation=arm, reviews=len(rows),
                   correct=len(correct_times) / len(rows),
                   error_rate=(len(rows) - len(correct_times)) / len(rows),
                   correct_seconds=median(correct_times) if correct_times else None,
                   seconds=median(float(r["seconds"]) for r in rows),
                   confidence=mean(int(r["confidence"]) for r in rows),
                   simplify=votes / len(rows), split_vote=int(0 < votes < len(rows)))


def compare(rows, field, outcome):
    # Keep unsuccessful cases in the primary comparison. They have no
    # completion time for a correct answer in the secondary comparison.
    known = [r for r in rows if r.get(field, "") != "" and r[outcome] is not None]
    n = sum(int(r["knalr"]) > 15 for r in known)
    if not 0 < n < len(known):
        return None
    def selected_mean(score):
        top = sorted(known, key=lambda r: (-int(r[score]), r["case"]))[:n]
        return mean(r[outcome] for r in top)
    return selected_mean("knalr") - selected_mean(field)


def summarize(folder, file):
    rows = list(ratings(folder, file))
    if not rows:
        raise ValueError("No ratings")
    write(folder / "results.csv", rows)
    for split, arm in sorted({(r["split"], r["explanation"]) for r in rows}):
        eligible = [r for r in rows if r["split"] == split and r["explanation"] == arm and r["reviews"] >= 2]
        print(split, "explanation", arm, len(eligible), "cases with repeated ratings")
        for unit in sorted({r["unit"] for r in eligible}):
            group = [r for r in eligible if r["unit"] == unit]
            metrics = {m: round(mean(r[m] for r in group), 3)
                       for m in ("correct", "seconds", "confidence", "simplify", "split_vote")}
            print(unit, len(group), metrics)
        if split != "held_out" or arm != "0":
            continue
        projects = {r["project"] for r in eligible}
        for field in ("depth", "lines", "cyclocomp", "jarl", "children", "interactions",
                      "context", "overlap", "handlers", "dependencies", "shared"):
            for outcome in ("error_rate", "correct_seconds", "simplify"):
                delta = compare(eligible, field, outcome)
                if delta is None:
                    continue
                values = [compare([r for r in eligible if r["project"] != p], field, outcome)
                          for p in projects]
                valid = [x for x in values if x is not None]
                print(field, outcome, "difference", round(delta, 3),
                      "leave-one-project-out range", (min(valid), max(valid)) if valid else "unavailable")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--prepare", type=Path, metavar="CACHE")
    mode.add_argument("--summarize", type=Path, metavar="CSV")
    parser.add_argument("--seed", type=int, default=2026)
    parser.add_argument("--per-group", type=int, default=3)
    args = parser.parse_args()
    if args.prepare:
        if args.per_group < 1:
            parser.error("--per-group must be positive")
        prepare(args.prepare, args.folder, args.seed, args.per_group)
    else:
        summarize(args.folder, args.summarize)
