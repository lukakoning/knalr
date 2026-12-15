#!/bin/sh
set -eu

HOME=$(mktemp -d)
HOME=$(cd "$HOME" && pwd -P)
export HOME SHELL=/bin/bash
export KNALR_INSTALL_DIR="$HOME/a user's bin"
unset ZDOTDIR
printf 'export KEEP=yes' > "$HOME/.bashrc"
touch "$HOME/.bash_profile"

KNALR_NO_MODIFY_PATH=1 sh install.sh
test ! -s "$HOME/.bash_profile"
sh install.sh
bash install.sh
test ! -e "$HOME/.profile"
test "$(grep -c '^# knalr$' "$HOME/.bashrc")" = 1
test "$(grep -c '^# knalr$' "$HOME/.bash_profile")" = 1
(
    . "$HOME/.bashrc"
    . "$HOME/.bash_profile"
    test "$KEEP" = yes
    test "$(command -v knalr)" = "$KNALR_INSTALL_DIR/knalr"
    test "$(printf '%s' "$PATH" | tr ':' '\n' | grep -Fxc "$KNALR_INSTALL_DIR")" = 1
    knalr check install.R --fail
)

SHELL=/bin/zsh sh install.sh
test -s "$HOME/.zshrc"
if command -v zsh >/dev/null; then
    zsh -f -c '. "$HOME/.zshrc"; test "$(command -v knalr)" = "$KNALR_INSTALL_DIR/knalr"'
fi

# Leave linked files and unrelated programs untouched.
ln -s "$HOME/untouched" "$HOME/.profile"
SHELL=/bin/sh sh install.sh
test ! -e "$HOME/untouched"
echo keep > "$KNALR_INSTALL_DIR/knalr"
if sh install.sh; then exit 1; fi
grep -qx keep "$KNALR_INSTALL_DIR/knalr"
