"""Run knalr and Jarl on the same explicit files, ignoring directory defaults."""
import json
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def run(cmd, src, ok):
    result = subprocess.run(cmd, cwd=src, stdout=subprocess.PIPE)
    if result.returncode not in ok:
        raise RuntimeError(f"{cmd[0]} failed with status {result.returncode}")
    return json.loads(result.stdout)


def measure(root, knalr):
    src = root / "src"
    shutil.copyfile(HERE.parent / "jarl.toml", src / "jarl.toml")
    paths = (root / "paths.txt").read_text(encoding="utf-8").splitlines()
    files, diagnostics = [], []
    for i in range(0, len(paths), 100):
        batch = paths[i:i + 100]
        report = run([knalr, "check", "--format", "json", "--explain", *batch], src, {0})
        assert report["schema_version"] == 2 and not report["errors"]
        assert {Path(f["path"]).as_posix() for f in report["files"]} == set(batch)
        files.extend(report["files"])
        report = run(["jarl", "check", "--no-default-exclude", "--output-format",
                      "json", *batch], src, {0, 1})
        diagnostics.extend(report["diagnostics"])
    assert all(d["message"]["name"] == "cyclomatic_complexity" for d in diagnostics)
    (root / "knalr.json").write_text(json.dumps({"files": files}), encoding="utf-8")
    (root / "jarl.json").write_text(json.dumps({"diagnostics": diagnostics}), encoding="utf-8")
    print(f"{len(files)} files and {len(diagnostics)} Jarl diagnostics")


if __name__ == "__main__":
    measure(Path(sys.argv[1]), str(Path(sys.argv[2]).resolve()))
