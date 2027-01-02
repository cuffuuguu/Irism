#!/bin/sh
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
# Ubuntu WSL images may have GTK but no CJK typefaces. Reuse local Windows fonts
# when available, without modifying the system font configuration.
if [ -d /mnt/c/Windows/Fonts ] && [ -z "${FONTCONFIG_FILE:-}" ] && [ -f /etc/fonts/fonts.conf ]; then
    cache="${XDG_CACHE_HOME:-$HOME/.cache}/irism-wsl"
    mkdir -p "$cache/fonts"
    for font in msjh.ttc msjhbd.ttc meiryo.ttc meiryob.ttc malgun.ttf malgunbd.ttf; do
        src=/mnt/c/Windows/Fonts/$font
        if [ -r "$src" ] && [ ! -e "$cache/fonts/$font" ]; then ln -s "$src" "$cache/fonts/$font" 2>/dev/null || :;fi
    done
    printf '%s\n' '<fontconfig><include>/etc/fonts/fonts.conf</include><dir prefix="relative">fonts</dir></fontconfig>' > "$cache/fonts.conf"
    export FONTCONFIG_FILE="$cache/fonts.conf"
fi
exec "$here/Irism" "$@"
