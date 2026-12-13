"""Fetch the locked CRAN sources and copy only regular R source files."""
import csv
import hashlib
from pathlib import Path, PurePosixPath
import tarfile
import urllib.request

HERE = Path(__file__).resolve().parent
EXAMPLES = {"shiny", "bslib", "shinyWidgets", "shinyjs", "shinyvalidate"}


def fetch(cache, package, version, sha256):
    archive = cache / f"{package}_{version}.tar.gz"
    if not archive.exists():
        for prefix in ("", f"Archive/{package}/"):
            url = f"https://cloud.r-project.org/src/contrib/{prefix}{archive.name}"
            try:
                data = urllib.request.urlopen(url, timeout=60).read()
            except OSError:
                continue
            if hashlib.sha256(data).hexdigest() == sha256:
                archive.write_bytes(data)
                break
    if not archive.exists() or hashlib.sha256(archive.read_bytes()).hexdigest() != sha256:
        raise ValueError(f"Missing archive or digest mismatch: {archive}")
    return archive


def extract(cache):
    cache.mkdir(parents=True, exist_ok=True)
    inputs = []
    with (HERE / "packages.csv").open() as manifest:
        for record in csv.DictReader(manifest):
            package = record["package"]
            with tarfile.open(fetch(cache, **record)) as tar:
                for member in tar:
                    path = PurePosixPath(member.name)
                    parts = path.parts
                    if not member.isfile() or path.suffix.lower() != ".r":
                        continue
                    if parts[:2] == (package, "R") and len(parts) == 3:
                        cohort = "package"
                    elif (package in EXAMPLES and parts[:2] == (package, "inst")
                          and parts[2] in {"examples", "examples-shiny"}):
                        cohort = "examples"
                    elif parts[:3] == (package, "inst", "doc"):
                        cohort = "vignettes"
                    else:
                        continue
                    if any(part.startswith(".") or "\\" in part or ":" in part for part in parts):
                        raise ValueError(member.name)
                    target = cache / "src" / cohort / path
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(tar.extractfile(member).read())
                    inputs.append(target.relative_to(cache / "src").as_posix())
    if len(set(inputs)) != len(inputs):
        raise ValueError("Duplicate input path")
    return sorted(inputs)


if __name__ == "__main__":
    import sys
    root = Path(sys.argv[1])
    paths = extract(root)
    (root / "paths.txt").write_text("\n".join(paths) + "\n", encoding="utf-8")
    print(f"{len(paths)} R files")
