# KodaOS 1.0 user profile — starts Wayland session safely on tty1 WITHOUT infinite login loops
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin:$PATH"
export WINE_NTSYNC=1
export PROTON_USE_NTSYNC=1

if [ -z "${WAYLAND_DISPLAY:-}" ] && [ "$(tty 2>/dev/null)" = "/dev/tty1" ] && [ -z "${KODA_SESSION_TRIED:-}" ]; then
    export KODA_SESSION_TRIED=1
    if ! /usr/local/bin/vibe-session 2>&1 | tee "$HOME/koda-session.log"; then
        echo ""
        echo "═════════════════════════════════════════════════════════════"
        echo "  KodaOS desktop exited — dropped safely to shell (no loop)."
        echo "  Log saved at ~/koda-session.log"
        echo "  Try: koda-doctor  OR  WLR_RENDERER=pixman vibe-session"
        echo "═════════════════════════════════════════════════════════════"
    fi
fi
