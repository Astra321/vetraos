---
name: vetra-ui-vault
description: Offline UI/UX component reference vault baked into VetraOS 2.2 at /usr/share/vibeos/ui-vault/ (24 React Bits, Shadcn/Radix, and Motion/Obsidian TSX components: SplitText, BlurText, ShinyText, DecryptedText, SpotlightCard, TiltedCard, BorderBeamCard, DoubleBezelCard, FloatingDock, GlassNavbar, CommandPalette, AnimatedTabs, AuroraBackground, DotGridBackground, ParticlesCanvas, MagnetButton, AnimatedList, GlassDialog, ToastStack, InfiniteMarquee, BentoGrid, PricingGrid, DataTable, SkeletonShimmer). Use whenever building React/Next.js/Tailwind UIs on VetraOS so components look premium and ship immediately offline.
---

# VetraOS Baked-In UI/UX Component Vault

VetraOS 2.2 ships with **24 production-grade React + TypeScript + Tailwind components** baked directly on disk (zero network required):

- **Catalog JSON:** `/usr/share/vibeos/ui-vault/components.json`
- **Individual TSX files:** `/usr/share/vibeos/ui-vault/tsx/*.tsx`
- **GUI Browser:** Press `Win + K` -> **UI Vault** tab -> search, `Copy TSX`, or `Drop to Projects`.

## Included Components
- **Text Effects (React Bits):** `SplitText.tsx`, `BlurText.tsx`, `ShinyText.tsx`, `DecryptedText.tsx`
- **Cards & Surfaces:** `SpotlightCard.tsx`, `TiltedCard.tsx`, `BorderBeamCard.tsx`, `DoubleBezelCard.tsx`
- **Navigation & Dock:** `FloatingDock.tsx`, `GlassNavbar.tsx`, `CommandPalette.tsx`, `AnimatedTabs.tsx`
- **Backgrounds:** `AuroraBackground.tsx`, `DotGridBackground.tsx`, `ParticlesCanvas.tsx`
- **Interactive:** `MagnetButton.tsx`, `AnimatedList.tsx`, `GlassDialog.tsx`, `ToastStack.tsx`, `InfiniteMarquee.tsx`
- **Layouts:** `BentoGrid.tsx`, `PricingGrid.tsx`, `DataTable.tsx`, `SkeletonShimmer.tsx`

## Usage for AI Agents
Before writing boilerplate animations or UI primitives from scratch, inspect `/usr/share/vibeos/ui-vault/tsx/` and copy/adapt the matching component into the user's project.
