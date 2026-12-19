"""Compare two local binaries on the locked corpus and a first-parent Git history."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import tempfile

from compare_v4 import extract_tests
from corpus import extract


def report(exe, directory, *args, mode="--explain"):
    raw = subprocess.check_output([exe, "check", "--format=json", *([mode] if mode else []),
                                   "--max-complexity=15", *args], cwd=directory)
    result = json.loads(raw)
    if result["errors"]:
        raise ValueError(result["errors"])
    return result


def index(data, *, expanded=True):
    result = {}
    for file in data["files"]:
        for r in file["regions"]:
            key = (Path(file["path"]).as_posix(), r["at"]["line"], r["at"]["column"],
                   r["unit"] in ("script", "chunk"))
            if key in result or (expanded and r["score"] != sum(p["points"] for p in r["contributions"])):
                raise ValueError(key)
            result[key] = r
    return result


def check_views(binary, path, now):
    summary = index(report(binary, path, ".", mode="--summary"), expanded=False)
    if now.keys() != summary.keys() or any(
        now[k][field] != summary[k][field] for k in now for field in ("unit", "score")
    ):
        raise ValueError(f"{path}: summary and explanation inventories differ")
    short = index(report(binary, path, ".", mode=None), expanded=False)
    if short.keys() != {k for k, r in now.items() if r["score"] > 15}:
        raise ValueError(f"{path}: short report and full findings differ")
    for k, r in short.items():
        if r.get("suggestion") and r.get("suggestion_at") not in [p["at"] for p in r["contributions"]]:
            raise ValueError(f"{k}: suggestion has no matching highlight")
    print(path.name, "matching inventories and findings, tips with highlights",
          sum(bool(r.get("suggestion")) for r in short.values()))
    if b"--advisories" in subprocess.check_output([binary, "check", "--help"]):
        data = report(binary, path, ".", mode="--advisories")
        notes = index(data, expanded=False)
        if data["above_limit"] != len(short) or any(notes.get(k) != r for k, r in short.items()):
            raise ValueError(f"{path}: advisories changed findings")
        extra = notes.keys() - short.keys()
        for key in extra:
            row = notes[key]
            if not row.get("advisories") or any(
                row[field] != now[key][field] for field in ("unit", "score")
            ):
                raise ValueError(f"{key}: missing note or inconsistent unit")
        kinds = Counter(a["kind"] for k in extra for a in notes[k]["advisories"])
        print(path.name, "additional units", len(extra), "zero scores",
              sum(notes[k]["score"] == 0 for k in extra), dict(kinds))


def compare(binaries, path, save):
    before, after = [report(exe, path, ".") for exe in binaries]
    save.write_bytes(json.dumps(after).encode())
    prev, now = index(before), index(after)
    if after.get("scoring_version", 0) >= 3:
        check_views(binaries[1], path, now)
    common = prev.keys() & now.keys()
    flagged = [{key for key, r in items.items() if r["score"] > 15} for items in (prev, now)]
    owners = Counter((prev[k]["unit"], now[k]["unit"]) for k in common
                     if prev[k]["unit"] != now[k]["unit"])
    print(path.name, "files", before["files_scored"], after["files_scored"],
          "regions", len(prev), len(now), "above", *map(len, flagged),
          "added", len(now.keys() - common), "removed", len(prev.keys() - common),
          "new flags", len(flagged[1] - flagged[0]), "cleared", len(flagged[0] - flagged[1]),
          "reclassified", dict(owners), "chunks", after.get("chunks"))
    for k in sorted(common):
        if prev[k]["score"] != now[k]["score"]:
            print("  rescored", k, prev[k]["score"], now[k]["score"])


def replay(binaries, repo, revision):
    # Skip a root commit, which has no before snapshot.
    history = subprocess.check_output(["git", "rev-list", "--first-parent", "--min-parents=1",
                                       revision, "--", "*.[Rr]", "*.[Rr]md", "*.qmd"], cwd=repo)
    commits = history.decode().splitlines()
    for exe in binaries:
        counts = Counter()
        for head in commits:
            data = report(exe, repo, "--base", head + "^", "--head", head)
            counts.update(c["kind"] for c in data["changes"])
            counts["regressions"] += data["regressions"]
        print(exe.name, len(commits), "commits", dict(counts))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cache", type=Path)
    parser.add_argument("binaries", type=Path, nargs=2)
    parser.add_argument("--repo", type=Path, default=Path("."))
    parser.add_argument("--revision", default="855c804")
    args = parser.parse_args()
    binaries = [path.resolve() for path in args.binaries]
    for binary in binaries:
        print(subprocess.check_output([binary, "--version"], text=True).strip())
    cache = args.cache.resolve()
    if len(extract(cache)) != 2377:
        raise ValueError("Unexpected corpus size")
    compare(binaries, cache / "src", cache / "audit-src.json")
    with tempfile.TemporaryDirectory() as tmp:
        tests = Path(tmp) / "tests"
        tests.mkdir()
        extract_tests(cache, tests)
        compare(binaries, tests, cache / "audit-tests.json")
    if (cache / "notebooks").exists():
        compare(binaries, cache / "notebooks", cache / "audit-notebooks.json")
    replay(binaries, args.repo, args.revision)
