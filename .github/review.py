"""Render knalr's JSON without interpreting repository text as workflow commands."""

import html
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def escape(text, *, attribute=False):
    text = text.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    if attribute:
        text = text.replace(",", "%2C").replace(":", "%3A")
    return text


def render(report):
    count = report["regressions"]
    lines = [
        "## knalr · R complexity",
        "",
        f"Changed R files **{report['files_changed']}** · "
        f"Regressions **{count}** · Limit **{report['max_complexity']}**",
        "",
    ]
    if report["errors"]:
        lines += ["**Incomplete comparison**", ""]
    details = []
    for error in report["errors"]:
        print(f"::error::{escape(error)}")
        details.append(error)
    for change in report["changes"]:
        if change["kind"] == "ambiguous":
            item = change["after"] or change["before"]
            details.append(f"Review ambiguous match at {item['path']}:{item['at']['line']}")
        if not change["regression"]:
            continue
        item = change["after"]
        old = change["before"]["score"] if change["before"] else "new"
        point = change["largest_new_contribution"]
        at = point["at"] if point else item["at"]
        message = f"{item['name']}  {old} -> {item['score']}  (limit {report['max_complexity']})"
        if point:
            message += f"  +{point['points']} for {point['kind']}"
        path = escape(item["path"], attribute=True)
        print(f"::warning file={path},line={at['line']},col={at['column']}::{escape(message)}")
        details.append(f"{item['path']}:{at['line']}  {message}")
    for finding in report["forwarding"] or []:
        first = finding["chain"][0]
        path = escape(first["path"], attribute=True)
        line = first["at"]["line"]
        chain = " -> ".join(site["name"] for site in finding["chain"])
        message = f"{finding['rule']}  {chain}  ({finding['arguments']} unchanged arguments)"
        print(f"::notice file={path},line={line}::{escape(message)}")
        details.append(f"{first['path']}:{line}  {message}")
    if details:
        # Keep each line inside an indented code block, including unusual filenames.
        for detail in details[:50]:
            lines.append("    " + html.escape(" ".join(detail.splitlines())[:500]))
        if len(details) > 50:
            lines += ["", "See the JSON report for the remaining items."]
    return "\n".join(lines) + "\n"


def main(executable):
    env = os.environ
    if not env["KNALR_BASE"] or not env["KNALR_HEAD"]:
        sys.exit("knalr requires base and head revisions outside pull_request events")
    limit = env["KNALR_LIMIT"]
    if not limit.isascii() or not limit.isdecimal():
        sys.exit("max-complexity must be a nonnegative integer")
    args = [
        executable, "check", "--format=json", f"--max-complexity={limit}",
        f"--base={env['KNALR_BASE']}", f"--head={env['KNALR_HEAD']}",
    ]
    for option in ("fail", "forwarders"):
        value = env[f"KNALR_{option.upper()}"].lower()
        if value not in ("true", "false"):
            sys.exit(f"knalr {option} must be true or false")
        if value == "true":
            args.append(f"--{option}")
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
        print(f"regressions={report['regressions']}", file=output)
        print(f"status={result.returncode}", file=output)


if __name__ == "__main__":
    main(sys.argv[1])
