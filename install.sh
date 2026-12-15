#!/bin/sh
# Install the released knalr executable without changing shell startup files.
(
    set -eu
    version=0.4.0
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            asset=knalr-linux-x86_64
            expected=01afd18f3e7d6e67a6efbdc18ad8d781254c5eb159eb20d48913906ebd08a963
            ;;
        Darwin-arm64)
            asset=knalr-macos-arm64
            expected=655dc13d7d8e2fe8f061118e5b0b581c6a886dfba62581176191190a51f5b4d4
            ;;
        *)
            echo "knalr supports Linux x86-64 and macOS on Apple silicon. See docs/setup.md for other systems." >&2
            exit 1
            ;;
    esac

    checksum() {
        if command -v sha256sum >/dev/null 2>&1; then
            sha256sum < "$1"
        else
            shasum -a 256 < "$1"
        fi
    }

    bin=${KNALR_INSTALL_DIR:-"$HOME/.local/bin"}
    mkdir -p "$bin"
    exe="$bin/knalr"
    if [ -e "$exe" ] || [ -L "$exe" ]; then
        if [ ! -f "$exe" ] || [ -L "$exe" ] || [ "$(checksum "$exe" | cut -d ' ' -f1)" != "$expected" ]; then
            echo "A different file exists at $exe. Move it or set KNALR_INSTALL_DIR." >&2
            exit 1
        fi
        "$exe" --version
    else
        tmp=$(mktemp "$bin/.knalr.XXXXXXXX")
        trap 'rm -f "$tmp"' EXIT
        curl --disable -fsSL --proto '=https' --retry 3 -o "$tmp" \
            "https://github.com/lukakoning/knalr/releases/download/v$version/$asset"
        if [ "$(checksum "$tmp" | cut -d ' ' -f1)" != "$expected" ]; then
            echo "SHA-256 mismatch for $asset. Installation stopped." >&2
            exit 1
        fi
        chmod 755 "$tmp"
        if ! "$tmp" --version; then
            echo "Couldn't run knalr. On Linux, check that you have glibc 2.34 or newer." >&2
            exit 1
        fi
        ln "$tmp" "$exe"
    fi

    echo "Installed in $bin"
    if [ "$(command -v knalr || true)" != "$exe" ]; then
        echo "Add $bin to PATH to use knalr in your terminal."
        if [ "$bin" = "$HOME/.local/bin" ]; then
            echo 'For this shell, run export PATH="$HOME/.local/bin:$PATH"'
        fi
    fi
)
