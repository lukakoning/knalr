"""Compare two knalr binaries on the same locked R sources and testthat files."""
import csv
from pathlib import Path, PurePosixPath
import sys
import tarfile
import tempfile

from corpus import HERE, extract, fetch
from recheck import probe_peaks, scan


def extract_tests(cache, destination):
    with (HERE / "packages.csv").open() as manifest:
        for record in csv.DictReader(manifest):
            package = record["package"]
            with tarfile.open(fetch(cache, **record)) as tar:
                for member in tar:
                    path = PurePosixPath(member.name)
                    if (not member.isfile() or path.suffix.lower() != ".r"
                            or path.parts[:-1] != (package, "tests", "testthat")
                            or not path.name.lower().startswith("test")):
                        continue
                    if "\\" in path.name or ":" in path.name:
                        raise ValueError(member.name)
                    target = destination / package / path.name
                    target.parent.mkdir(exist_ok=True)
                    with target.open("xb") as output:
                        output.write(tar.extractfile(member).read())


def index(files):
    for file in files:
        for region in file["regions"]:
            at = region["at"]
            # The first call can share position 1:1 with the script.
            key = (Path(file["path"]).as_posix(), at["line"], at["column"],
                   region["name"] == "<script>")
            yield key, region


def compare(directory, binaries):
    a, b = [scan(binary, directory, ".") for binary in binaries]
    paths = {file["path"] for file in a}
    assert paths == {file["path"] for file in b}
    print(len(paths), "files")
    old, new = dict(index(a)), dict(index(b))
    for group in ("package", "examples", "vignettes") if directory.name == "src" else ("tests",):
        for script in (False, True):
            def cohort(table):
                return {k for k in table if k[-1] == script and
                        (group == "tests" or k[0].startswith(group + "/"))}

            before, after = cohort(old), cohort(new)
            changed = sum(old[k]["score"] != new[k]["score"] for k in before & after)
            print(group, "scripts" if script else "bodies", len(before), "->", len(after),
                  "rescored", changed, "above 15", sum(old[k]["score"] > 15 for k in before),
                  "->", sum(new[k]["score"] > 15 for k in after))
    for k in sorted(old.keys() | new.keys()):
        previous, current = old.get(k, {}).get("score", 0), new.get(k, {}).get("score", 0)
        if (previous > 15) != (current > 15):
            print(k[0], k[1], (new.get(k) or old[k])["name"], previous, "->", current)


if __name__ == "__main__":
    cache, *binaries = [Path(arg).resolve() for arg in sys.argv[1:]]
    assert len(binaries) == 2
    before, after = map(probe_peaks, binaries)
    assert len(before) == 40 and before == after, "Original probe scores changed"
    print("All 40 original probe peaks agree")
    paths = extract(cache)
    assert len(paths) == 2377
    compare(cache / "src", binaries)
    with tempfile.TemporaryDirectory() as tmp:
        tests = Path(tmp) / "tests"
        tests.mkdir()
        extract_tests(cache, tests)
        print(len(list(tests.iterdir())), "packages with tests")
        compare(tests, binaries)
