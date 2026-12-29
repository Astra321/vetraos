#!/usr/bin/env bash
# Run this ONCE inside VetraOS 2.2 to pull the entire VetraOS repo + Antigravity handoff & artifacts
# from your Windows C: drive into ~/Projects/VetraOS!
set -euo pipefail

echo "→ Mounting Windows C: read-only at ~/Windows-C..."
/usr/local/bin/koda-winbridge mount || true

WIN_REPO="$HOME/Windows-C/Users/ahmed/Documents/VibeOS"
WIN_BRAIN="$HOME/Windows-C/Users/ahmed/.gemini/antigravity/brain/aa22763a-b429-47ee-94f5-8804b616d6ef"
DEST="$HOME/Projects/VetraOS"

if [ ! -d "$WIN_REPO" ]; then
  echo "ERROR: Could not find $WIN_REPO (ensure ~/Windows-C is mounted)."
  exit 1
fi

mkdir -p "$DEST"
echo "→ Syncing VetraOS source repo into $DEST (excluding heavy build/target folders)..."
rsync -a --info=progress2 \
  --exclude='target/' \
  --exclude='build/' \
  --exclude='.git/' \
  "$WIN_REPO/" "$DEST/"

if [ -d "$WIN_BRAIN" ]; then
  echo "→ Copying conversation roadmap artifacts & design assets into $DEST/handoff/..."
  mkdir -p "$DEST/handoff"
  cp -f "$WIN_BRAIN"/*.md "$WIN_BRAIN"/*.jpg "$DEST/handoff/" 2>/dev/null || true
fi

echo ""
echo "✓ DONE! Your entire VetraOS repo + handoff briefing is ready at:"
echo "    $DEST"
echo ""
echo "Next: Open $DEST in Antigravity on VetraOS and send:"
echo '  "Read VETRAOS_HANDOFF.md and continue developing VetraOS natively right here!"'
