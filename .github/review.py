"""Render knalr's JSON without interpreting repository text as workflow commands."""

import hashlib
import html
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


VERSION = "0.7.0"
RELEASES = {
    ("Linux", "X64"): (
        "knalr-linux-x86_64",
        "80ef77fcb69bb0d2ccf6dfd42500c20a18c079a98394b1c30a4befd9cde6380d",
    ),
    ("macOS", "ARM64"): (
        "knalr-macos-arm64",
        "6a7bcc57e9c196e8ccd29595eb141ad6f3c6055fce137befd5d85e319ad5d4fe",
    ),
    ("Windows", "X64"): (
        "knalr-windows-x86_64.exe",
        "a7816e75976bd599f33a19661fc847e9e34c7a8540120c26a83208547b61e2a5",
    ),
}


def download_checker():
    runner = os.environ["RUNNER_OS"], os.environ["RUNNER_ARCH"]
    if runner not in RELEASES:
        sys.exit(f"No knalr release for {runner}. Try ubuntu-latest.")
    name, expected = RELEASES[runner]
    path = Path(tempfile.mkdtemp(dir=os.environ["RUNNER_TEMP"])) / name
    url = f"https://github.com/lukakoning/knalr/releases/download/v{VERSION}/{name}"
    subprocess.run(
        ["curl", "--disable", "--proto", "=https", "-fsSL", "--retry", "3", "--max-time", "90",
         "--output", path, url],
        cwd=path.parent,
        check=True,
    )
    if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
        path.unlink()
        sys.exit(f"SHA-256 mismatch for {name}. Refusing to run knalr.")
    path.chmod(0o700)
    return path


def escape(text, *, attribute=False):
    text = text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    if attribute:
        text = text.replace(",", "%2C").replace(":", "%3A")
    return text


def render(report):
    count = report.get("regressions", 0)
    limits = report.get("limits", {})
    default = report.get("max_complexity", 15)
    policy = f"Limit **{default}**"
    if limits:
        overrides = ", ".join(f"{key} **{value}**" for key, value in limits.items())
        policy = f"Default **{default}** · {overrides}"
    if report.get("weights"):
        policy += " · Project weights from base knalr.toml"
    lines = [
        "## knalr · R complexity",
        f"CLI {report.get('cli_version', VERSION)} · Scoring rules {report.get('scoring_version', 1)}",
        "",
        f"Changed R files **{report.get('files_changed', 0)}** · "
        f"Regressions **{count}** · {policy}",
        "",
    ]
    if report["errors"]:
        lines += ["**Incomplete comparison**", ""]
    details = []
    for error in report["errors"]:
        if isinstance(error, dict):
            error = error["message"]
        print(f"::error::{escape(error)}")
        details.append(error)
    for item in report.get("head_findings", []):
        details.append(f"Head only (uncompared) {item['path']}:{item['at']['line']} score {item['score']}")
    # Keep regressions visible before the summary is clipped to 50 entries.
    def priority(change):
        if change["regression"]:
            return 0
        item = change["after"] or change["before"]
        return 1 if item["score"] > limits.get(item["unit"], default) else 2

    for change in sorted(report.get("changes", []), key=priority):
        if change["kind"] == "ambiguous":
            item = change["after"] or change["before"]
            limit = limits.get(item["unit"], default)
            side = "head" if change["after"] else "base"
            details.append(f"Review ambiguous {side} match at {item['path']}:{item['at']['line']} "
                           f"(score {item['score']}, limit {limit})")
        if not change["regression"]:
            continue
        item = change["after"]
        old = change["before"]["score"] if change["before"] else "new"
        point = change["largest_new_contribution"]
        at = point["at"] if point else item["at"]
        name = item["name"]
        if item.get("callback"):
            name = f"{item['callback']} callback"
        if item.get("enclosing_name"):
            name += f" in {item['enclosing_name']}"
        unit = "line" if item["lines"] == 1 else "lines"
        limit = limits.get(item.get("unit"), default)
        message = (
            f"{name}  {old} -> {item['score']}  (limit {limit}, "
            f"{item['lines']} {unit}, depth {item['max_depth']})"
        )
        if change.get("newly_over_unit_limit"):
            previous = change["before"]
            old_limit = limits.get(previous["unit"], default)
            message += f"  {previous['unit']} limit {old_limit} -> {item['unit']} limit {limit}"
        if point:
            if "previous_points" in point:
                message += f"  {point['kind']} cost {point['previous_points']} -> {point['points']}"
            else:
                unit = "point" if point["points"] == 1 else "points"
                message += f"  Unmatched {point['kind']} worth {point['points']} {unit}"
            if point["parent"]:
                message += f" inside {point['parent']}"
                if point.get("parent_at"):
                    message += f" on line {point['parent_at']['line']}"
        if item.get("suggestion"):
            message += f"  {item['suggestion']}"
        path = escape(item["path"], attribute=True)
        print(f"::warning file={path},line={at['line']},col={at['column']}::{escape(message)}")
        details.append(f"{item['path']}:{at['line']}  {message}")
    if details:
        # Keep each line inside an indented code block, including unusual filenames.
        for detail in details[:50]:
            lines.append("    " + html.escape(" ".join(detail.splitlines())[:500]))
        if len(details) > 50:
            lines += ["", "See the JSON report for the remaining items."]
    return "\n".join(lines) + "\n"


def main():
    env = os.environ
    if not env["KNALR_BASE"] or not env["KNALR_HEAD"]:
        sys.exit("knalr requires base and head revisions outside pull_request events")
    limit = env["KNALR_LIMIT"]
    if limit and (not limit.isascii() or not limit.isdecimal()):
        sys.exit("max-complexity must be a nonnegative integer")
    fail = env["KNALR_FAIL"].lower()
    if fail not in ("true", "false"):
        sys.exit("knalr fail must be true or false")
    args = [
        download_checker(), "check", "--format=json",
        f"--base={env['KNALR_BASE']}", f"--head={env['KNALR_HEAD']}",
    ]
    if limit:
        args.append(f"--max-complexity={limit}")
    if fail == "true":
        args.append("--fail")
    result = subprocess.run(args, cwd=env["KNALR_DIRECTORY"], capture_output=True)
    if result.returncode not in (0, 1, 2) or not result.stdout:
        sys.exit(f"knalr failed to produce JSON (exit {result.returncode})")
    report = json.loads(result.stdout)
    path = Path(tempfile.mkdtemp(dir=env["RUNNER_TEMP"])) / "knalr.json"
    path.write_bytes(result.stdout)
    with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        summary.write(render(report))
    with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"report={path}", file=output)
        print(f"regressions={report.get('regressions', 0)}", file=output)
        print(f"status={result.returncode}", file=output)


if __name__ == "__main__":
    main()
