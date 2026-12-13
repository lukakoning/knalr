"""Install the native knalr executable as a wheel script for uv tool install."""

import hashlib
from pathlib import Path
import tempfile
from urllib.request import urlopen

from hatchling.builders.hooks.plugin.interface import BuildHookInterface
from packaging.tags import platform_tags


class KnalrBinary(BuildHookInterface):
    def initialize(self, version, build_data):
        binaries = self.config["binaries"]
        platform = next((tag for tag in platform_tags() if tag in binaries), None)
        if platform is None:
            raise RuntimeError("No compatible knalr binary. See docs/setup.md for source builds.")

        asset, expected = binaries[platform]
        release = self.metadata.version
        url = f"https://github.com/lukakoning/knalr/releases/download/v{release}/{asset}"
        with urlopen(url, timeout=60) as response:
            data = response.read()
        if hashlib.sha256(data).hexdigest() != expected:
            raise RuntimeError(f"SHA-256 mismatch for {asset}")

        self.temp = tempfile.TemporaryDirectory()
        name = "knalr.exe" if asset.endswith(".exe") else "knalr"
        exe = Path(self.temp.name) / name
        exe.write_bytes(data)
        exe.chmod(0o755)
        build_data["pure_python"] = False
        build_data["tag"] = f"py3-none-{platform}"
        build_data["shared_scripts"][str(exe)] = name

    def finalize(self, version, build_data, artifact_path):
        self.temp.cleanup()
