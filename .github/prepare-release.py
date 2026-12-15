"""Collect verified CLI binaries from one successful push to knalr's main branch."""

import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import zipfile


REPO = "lukakoning/knalr"
BUILDS = {
    "x86_64-unknown-linux-gnu": "knalr-linux-x86_64",
    "aarch64-apple-darwin": "knalr-macos-arm64",
    "x86_64-pc-windows-msvc": "knalr-windows-x86_64.exe",
}


def api(path):
    return subprocess.check_output(["gh", "api", f"repos/{REPO}/actions/{path}"])


def binary(artifact, name):
    archive = api(f"artifacts/{artifact['id']}/zip")
    if "sha256:" + hashlib.sha256(archive).hexdigest() != artifact["digest"]:
        raise SystemExit(f"Archive checksum mismatch for {name}")
    with zipfile.ZipFile(io.BytesIO(archive)) as files:
        data = files.read(name)
        digest = hashlib.sha256(data).hexdigest()
        if files.read("SHA256SUMS").decode().split() != [digest, name]:
            raise SystemExit(f"Executable checksum mismatch for {name}")
    return data, digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=int, help="CI run ID")
    parser.add_argument("version", help="CLI version, e.g. 0.4.0")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version):
        parser.error("Expected a numeric major.minor.patch version")

    run = json.loads(api(f"runs/{args.run}"))
    if not (
        run["path"] == ".github/workflows/ci.yml"
        and run["event"] == "push"
        and run["head_branch"] == "main"
        and run["head_repository"]["full_name"] == REPO
        and run["conclusion"] == "success"
    ):
        parser.error("Expected a successful main branch CI push")

    artifacts = json.loads(api(f"runs/{args.run}/artifacts"))["artifacts"]
    assets = {}
    checksums = []
    for host, output in BUILDS.items():
        name = f"knalr-{args.version}-{host}"
        matches = [a for a in artifacts if a["name"] == name and not a["expired"]]
        if len(matches) != 1:
            parser.error(f"Expected one available artifact named {name}")
        exe = "knalr.exe" if output.endswith(".exe") else "knalr"
        assets[output], digest = binary(matches[0], exe)
        checksums.append(f"{digest}  {output}\n")

    dest = Path("target") / f"knalr-{args.version}"
    dest.mkdir(parents=True, exist_ok=False)
    for name, data in assets.items():
        (dest / name).write_bytes(data)
    (dest / "SHA256SUMS").write_bytes("".join(checksums).encode())
    notes = dest.parent / f"release-notes-v{args.version}.md"
    notice = (
        "> **Experimental** · knalr was developed with AI as an experiment. "
        "Scoring rules may change between releases.\n\n"
        if args.version.startswith("0.") else ""
    )
    notes.write_text(notice, encoding="utf-8")
    print(f"Add release notes to {notes}")
    print(f"Prepared {dest} for v{args.version} at {run['head_sha']}")
    print("".join(checksums), end="")


if __name__ == "__main__":
    main()
