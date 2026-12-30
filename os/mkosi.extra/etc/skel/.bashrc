# VetraOS 2.6 (Obsidian) interactive shell configuration
case $- in
  *i*) ;;
  *) return ;;
esac

export PATH="$HOME/.local/bin:$HOME/.cargo/bin:/usr/local/bin:$PATH"
[ -e /dev/ntsync ] && export WINE_NTSYNC=1 PROTON_USE_NTSYNC=1
if [ -n "${WAYLAND_DISPLAY:-}" ] && command -v zed >/dev/null 2>&1; then
  export EDITOR="zed --wait"
else
  export EDITOR="nano"
fi
[ -f "$HOME/.vibeos/env" ] && source "$HOME/.vibeos/env"
[ -f "$HOME/.vibeos/ai-env.sh" ] && source "$HOME/.vibeos/ai-env.sh"

ai() { nohup /usr/local/bin/vetra-ai-studio "$@" </dev/null >/dev/null 2>&1 & }
alias db='vetra-db'
alias uivault='ls /usr/share/vibeos/ui-vault/tsx'
alias update='vetra-update'

# Modern Rust CLI shortcuts
command -v eza >/dev/null 2>&1 && {
  alias ls='eza --icons --group-directories-first'
  alias ll='eza -la --icons --group-directories-first --git'
  alias la='eza -a --icons --group-directories-first'
  alias lt='eza --tree --level=2 --icons'
}
command -v batcat >/dev/null 2>&1 && alias bat='batcat'
command -v fdfind >/dev/null 2>&1 && alias fd='fdfind'
command -v lazygit >/dev/null 2>&1 && alias lg='lazygit'

# Clean VetraOS CLI aliases (backwards-compatible with vibe-* too)
alias vetra-shell='vibe-shell'
alias vetra-exe='vibe-exe'
alias vetra-skills='vibe-skills'
alias vetra-wizard='vibe-wizard'
alias vetra-box='vibe-box'
alias vetra-stack='vibe-stack'
alias vetra-doctor='vibe-doctor'
alias vetra-gpu='vibe-gpu'
alias vetra-record='vibe-record'
alias vetra-explain='vibe-explain'
alias vetra-snip='koda-snip'
alias vetra-colorpick='koda-colorpick'
alias vetra-focus='koda-focus'
alias vetra-lock='koda-lock'
alias vetra-drop='koda-drop'
alias vetra-winbridge='koda-winbridge'
alias vetra-wallpaper='koda-wallpaper'
alias vetra-installer='koda-installer'
alias vetra-fetch='koda-fetch'

# Smart directory jumping (zoxide), fuzzy history (fzf), per-project env (direnv), Starship prompt
command -v zoxide >/dev/null 2>&1 && eval "$(zoxide init bash)"
command -v direnv >/dev/null 2>&1 && eval "$(direnv hook bash)"
[ -f /usr/share/doc/fzf/examples/key-bindings.bash ] && source /usr/share/doc/fzf/examples/key-bindings.bash

if command -v starship >/dev/null 2>&1; then
  eval "$(starship init bash)"
else
  PS1='\[\e[1;36m\]vetra\[\e[0;90m\]@\[\e[1;34m\]vetraos \[\e[0;37m\]\w \[\e[1;36m\]❯\[\e[0m\] '
fi

# Show VetraOS system banner on interactive terminals
if [ -x /usr/local/bin/koda-fetch ]; then
  /usr/local/bin/koda-fetch
fi
