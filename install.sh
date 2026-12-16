#!/bin/sh
# Install the released knalr executable and set up PATH for the current user.
(
    set -eu
    version=0.6.0
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            asset=knalr-linux-x86_64
            expected=951920f40c295144677d642c186b403477169ec6c6628eb89971489bd251d778
            previous=510176da5d106e2ba13b83425ba94e4367bab05bdd2f736b06442ca9ef568e1c
            ;;
        Darwin-arm64)
            asset=knalr-macos-arm64
            expected=1d626e752c374f696feece49bdaf86cd48310bad4197881966f09e318a812c5d
            previous=6cd18768f5c0dab7e6faef63b7967c928bfb7113e47f44c8e6a6bacb40178e4e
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
    case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac
    mkdir -p "$bin"
    bin=$(CDPATH= cd -- "$bin" && pwd -P)
    exe="$bin/knalr"
    current=
    if [ -e "$exe" ] || [ -L "$exe" ]; then
        if [ -f "$exe" ] && [ ! -L "$exe" ]; then
            current=$(checksum "$exe" | cut -d ' ' -f1)
        fi
        if [ "$current" != "$expected" ] && [ "$current" != "$previous" ]; then
            echo "A different file exists at $exe. Move it or set KNALR_INSTALL_DIR." >&2
            exit 1
        fi
    fi
    if [ "$current" = "$expected" ]; then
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
        if [ "$current" = "$previous" ]; then
            [ ! -L "$exe" ] && [ -f "$exe" ] && [ "$(checksum "$exe" | cut -d ' ' -f1)" = "$previous" ] || exit 1
            mv -f "$tmp" "$exe"
        else
            ln "$tmp" "$exe"
        fi
    fi

    printf 'Installed in %s\n' "$bin"
    case ":$PATH:" in
        *":$bin:"*) exit 0 ;;
    esac

    # A piped installer cannot change its parent shell. Print a command
    # for that shell and save the same directory for future sessions.
    case "$bin" in
        *:*|*'
'*) echo 'Choose an install directory without colons or newlines.' >&2; exit 0 ;;
    esac
    quoted=$(printf '%s' "$bin" | sed "s/'/'\\\\''/g")
    line="case \":\${PATH-}:\" in *':$quoted:'*) ;; *) export PATH=\"\${PATH:+\$PATH:}\"'$quoted' ;; esac"
    printf 'For this terminal, run: export PATH="$PATH":%s\n' "'$quoted'"
    if [ "${KNALR_NO_MODIFY_PATH:-}" = 1 ]; then exit 0; fi

    add_path() {
        file=$1
        case "$file" in /*) ;; *) return 1 ;; esac
        if [ -L "$file" ] || { [ -e "$file" ] && [ ! -f "$file" ]; }; then
            return 1
        fi
        if [ -f "$file" ]; then
            [ -r "$file" ] || return 1
            if grep -Fqx "$line" "$file"; then return 0; fi
        fi
        printf '\n# knalr\n%s\n' "$line" >> "$file" || return 1
        printf 'Added knalr to %s for new terminals.\n' "$file"
    }

    setup_path() {
        shell=${SHELL:-}
        [ -n "${HOME:-}" ] || return 1
        case "${shell##*/}" in
            zsh) add_path "${ZDOTDIR:-$HOME}/.zshrc" ;;
            bash)
                add_path "$HOME/.bashrc" || return 1
                for profile in .bash_profile .bash_login .profile; do
                    if [ -f "$HOME/$profile" ]; then
                        add_path "$HOME/$profile"
                        return
                    fi
                done
                add_path "$HOME/.profile" ;;
            sh|dash) add_path "$HOME/.profile" ;;
            *) return 1 ;;
        esac
    }
    if ! setup_path; then
        printf 'For future terminals, add %s to PATH in your shell startup file.\n' "$bin" >&2
    fi
)
