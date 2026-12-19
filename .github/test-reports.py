"""Exercise the JSON contract and the Action renderer on a temporary Git repository."""
from contextlib import redirect_stdout
import html
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

from unittest.mock import patch

from jsonschema import Draft7Validator

exe = Path(sys.argv[1]).resolve()
schema = json.loads(Path("docs/report.schema.json").read_bytes())
Draft7Validator.check_schema(schema)
validator = Draft7Validator(schema)
action = runpy.run_path(".github/review.py")
render = action["render"]


def check(status, *args, save=None):
    command = [exe, "check", "--format=json", "--max-complexity=1", "--fail", *args]
    result = subprocess.run(command, cwd=root, capture_output=True)
    assert result.returncode == status, result
    report = json.loads(result.stdout)
    validator.validate(report)
    if save:
        example = Path("docs/reports", save + ".json")
        if "--write" in sys.argv:
            example.parent.mkdir(exist_ok=True)
            example.write_bytes((json.dumps(report, indent=2) + "\n").encode())
        validator.validate(json.loads(example.read_bytes()))
    with redirect_stdout(io.StringIO()):
        return html.unescape(render(report))


def commit():
    subprocess.run(["git", "add", "f.R"], cwd=root, check=True)
    subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                    "-c", "commit.gpgSign=false", "-c", "core.hooksPath=disabled-hooks",
                    "commit", "-qm", "base"], cwd=root, check=True)


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    path = root / "f.R"
    path.write_text("f <- function(x) if (x) 1\n")
    commit()
    path.write_text("f <- function(x) if (x) if (y) 1\n")
    check(1, "f.R", save="finding")
    assert "1 -> 3" in check(1, "--base=HEAD", save="increase")
    config = root / "knalr.toml"
    config.write_bytes(Path("examples/knalr.example.toml").read_bytes())
    assert "Project weights" in check(1, "f.R")
    config.write_text("[weights]\nif = {base = 2, nesting = 3}\nelse = 0\n")
    check(1, "f.R")
    assert "Project weights" not in check(1, "--base=HEAD")
    config.unlink()
    path.write_text("""f <- function() if(a) if(b) if(c) if(d) 1
g <- function() { if(a) x <- 1; if(x) x <- 2; if(x) work() }
mixed <- function() { if(a) x <- 1; if(x) y <- 2; if(y) work() }
total <- function(x, y) x |> left_join(y) |> summarise(amount = sum(value))
h <- function() { v <- reactiveVal(); observe(v(1)); observe(v(2)) }
left_join(a, left_join(b, select(c, id)))
case_when(10 < x ~ 1, x > 20 ~ 2)
""")
    for mode in ["f.R", "--base=HEAD"]:
        data = json.loads(subprocess.check_output(
            [exe, "check", "--format=json", "--advisories", "--fail", mode], cwd=root))
        validator.validate(data)
        regions = ([item["after"] for item in data["changes"] if item.get("after")]
                   if "changes" in data else data["files"][0]["regions"])
        assert {a["kind"] for row in regions for a in row["advisories"]} == {
            "decision_depth", "data_depth", "dependent_tests", "dependency_chain",
            "shared_writers", "covered_cases", "join_aggregate"}
    commit()
    path.write_text(path.read_text().replace("x > 20 ~ 2", "x > 20 ~ 2, x > 20 ~ 3"))
    check(0, "--base=HEAD", "--advisories")
    path.write_text("observeEvent(input$old, if (x) 1)\n")
    commit()
    path.write_text("observeEvent(input$new, if (x) if (y) 2)\n")
    assert "score 3, limit 1" in check(0, "--base=HEAD", "--summary", save="ambiguous")
    path.write_text("x <- (\n")
    check(2, "f.R", save="error")
    commit()
    path.write_text("f <- function(x) if (x) if (y) 1\n")
    assert "Head only" in check(2, "--base=HEAD")
    assert "Incomplete comparison" in check(2, "--head=HEAD")

    # Exercise the Action's status and artifact handoff with the local CLI.
    commit()
    env = dict(KNALR_BASE="HEAD^", KNALR_HEAD="HEAD", KNALR_LIMIT="1", KNALR_FAIL="false",
               KNALR_DIRECTORY=folder, RUNNER_TEMP=folder, GITHUB_OUTPUT=str(root / "output"),
               GITHUB_STEP_SUMMARY=str(root / "summary"))
    main = action["main"]
    with patch.dict(os.environ, env), patch.dict(main.__globals__, download_checker=lambda: exe):
        with redirect_stdout(io.StringIO()):
            main()
    outputs = dict(line.split("=", 1) for line in (root / "output").read_text().splitlines())
    assert outputs["status"] == "2"
    incomplete = json.loads(Path(outputs["report"]).read_bytes())
    validator.validate(incomplete)
    assert incomplete["errors"] and incomplete["head_findings"] and not incomplete["changes"]

    # A long run of uncertain matches must not crowd out a regression.
    increased = json.loads(Path("docs/reports/increase.json").read_bytes())
    ambiguous = json.loads(Path("docs/reports/ambiguous.json").read_bytes())
    increased["changes"] = ambiguous["changes"] * 30 + increased["changes"]
    with redirect_stdout(io.StringIO()):
        assert "1 -> 3" in html.unescape(render(increased))
