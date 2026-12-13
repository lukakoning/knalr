#!/bin/sh
# Install the released knalr executable without changing shell startup files.
(
    set -eu
    version=0.3.0
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            asset=knalr-linux-x86_64
            expected=88b34a6361a1ce7107147885d2eff911b1cb9d24bfd00bae402a409a3d891db3
            ;;
        Darwin-arm64)
            asset=knalr-macos-arm64
            expected=7c97ad30cd4f4088faa3be2209f7876c275ee9ca84fa2a34879bdb45e1c8c387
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
