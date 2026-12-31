# VetraOS user profile — loads .bashrc and starts Wayland session safely on tty1
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin:$PATH"
[ -e /dev/ntsync ] && export WINE_NTSYNC=1 PROTON_USE_NTSYNC=1

if [ -n "${BASH_VERSION:-}" ] && [ -f "$HOME/.bashrc" ]; then
    . "$HOME/.bashrc"
fi

if [ -z "${WAYLAND_DISPLAY:-}" ] && [ "$(tty 2>/dev/null)" = "/dev/tty1" ] && [ -z "${KODA_SESSION_TRIED:-}" ]; then
    export KODA_SESSION_TRIED=1
    if ! /usr/local/bin/vibe-session >"$HOME/koda-session.log" 2>&1; then
        echo ""
        echo "═════════════════════════════════════════════════════════════"
        echo "  VetraOS desktop exited — dropped safely to shell (no loop)."
        echo "  Log saved at ~/koda-session.log"
        echo "  Try: vibe-doctor  OR  WLR_RENDERER=pixman vibe-session"
        echo "═════════════════════════════════════════════════════════════"
    elif [ -e "${XDG_RUNTIME_DIR:-/nonexistent}/vetra-logout" ]; then
        # "Log out" was pressed: end this login too, so that the sign-in starts again
        rm -f "$XDG_RUNTIME_DIR/vetra-logout"
        exit 0
    fi
fi
