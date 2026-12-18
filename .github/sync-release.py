"""Verify the embedded release tables, or update them from verified assets."""
import argparse
import hashlib
import json
from pathlib import Path
import re

MANIFEST = Path(".github/releases.json")
FILES = ["install.R", "install.sh", "install.ps1", "pyproject.toml", ".github/review.py",
         ".github/test-install.R", ".github/workflows/ci.yml"]


def verify(meta, texts):
    for path, text in texts.items():
        previous = path.endswith("ci.yml")
        version = meta["previous" if previous else "current"]["version"]
        if version not in text:
            raise ValueError(f"{path} missing expected release {version}")
        if path.endswith(("test-install.R", "ci.yml")):
            continue
        keys = ["current", "previous"] if path.startswith("install.") else ["current"]
        expected = [digest for key in keys for asset, digest in meta[key]["assets"].items()
                    if (not path.endswith(".ps1") or asset.endswith(".exe"))
                    and (not path.endswith(".sh") or not asset.endswith(".exe"))]
        if path.endswith(".sh"):
            expected = [expected[i] for i in (0, 2, 1, 3)]
        if re.findall(r"[0-9a-f]{64}", text) != expected:
            raise ValueError(f"{path} has inconsistent release checksums")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update", metavar="VERSION")
    args = parser.parse_args()
    old = json.loads(MANIFEST.read_bytes())
    texts = {name: Path(name).read_text(encoding="utf-8") for name in FILES}
    verify(old, texts)
    if not args.update:
        return
    if not re.fullmatch(r"\d+\.\d+\.\d+", args.update) or args.update == old["current"]["version"]:
        parser.error("Expected a new X.Y.Z version")
    folder = Path("target") / f"knalr-{args.update}"
    assets = {name: hashlib.sha256((folder / name).read_bytes()).hexdigest()
              for name in old["current"]["assets"]}
    sums = (folder / "SHA256SUMS").read_text().splitlines()
    if sorted(sums) != sorted(f"{digest}  {name}" for name, digest in assets.items()):
        raise ValueError("Release files do not match SHA256SUMS")
    new = {"current": {"version": args.update, "assets": assets}, "previous": old["current"]}
    mapping = {}
    for key in old:
        mapping[old[key]["version"]] = new[key]["version"]
        for name, digest in old[key]["assets"].items():
            mapping[digest] = new[key]["assets"][name]
    pattern = re.compile("|".join(map(re.escape, mapping)))
    for path in texts:
        if path.endswith("ci.yml"):
            texts[path] = texts[path].replace("PREVIOUS_VERSION: " + old["previous"]["version"],
                                              "PREVIOUS_VERSION: " + new["previous"]["version"])
        else:
            texts[path] = pattern.sub(lambda m: mapping[m[0]], texts[path])
    verify(new, texts)
    for path, text in texts.items():
        Path(path).write_bytes(text.encode())
    MANIFEST.write_bytes((json.dumps(new, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
