#!/usr/bin/env python3
"""Generates VetraOS 2.2 Offline UI/UX Reference Vault (24 React Bits, Shadcn & Motion components)."""
import json
import os
import sys

OUT_DIR = sys.argv[1] if len(sys.argv) > 1 else "/workspace/os/mkosi.extra/usr/share/vibeos/ui-vault"
TSX_DIR = os.path.join(OUT_DIR, "tsx")
os.makedirs(TSX_DIR, exist_ok=True)

COMPONENTS = [
    # ─── TEXT EFFECTS (React Bits inspired) ───
    {
        "id": "split-text",
        "name": "SplitText",
        "category": "Text",
        "source": "React Bits",
        "description": "Staggered per-character spring reveal for editorial hero headlines.",
        "deps": "framer-motion · Tailwind",
        "filename": "SplitText.tsx",
        "code": """import { motion } from "framer-motion";

interface SplitTextProps {
  text: string;
  className?: string;
  delayStep?: number;
}

export function SplitText({ text, className = "", delayStep = 0.03 }: SplitTextProps) {
  return (
    <span className={`inline-flex flex-wrap ${className}`} aria-label={text}>
      {text.split("").map((char, i) => (
        <motion.span
          key={i}
          initial={{ opacity: 0, y: 24, filter: "blur(6px)" }}
          animate={{ opacity: 1, y: 0, filter: "blur(0px)" }}
          transition={{ duration: 0.45, delay: i * delayStep, ease: [0.22, 1, 0.36, 1] }}
          className="inline-block whitespace-pre"
        >
          {char}
        </motion.span>
      ))}
    </span>
  );
}
""",
    },
    {
        "id": "blur-text",
        "name": "BlurText",
        "category": "Text",
        "source": "React Bits",
        "description": "Word-by-word de-blur entrance triggered on scroll viewport entry.",
        "deps": "framer-motion · Tailwind",
        "filename": "BlurText.tsx",
        "code": """import { motion } from "framer-motion";

export function BlurText({ text, className = "" }: { text: string; className?: string }) {
  return (
    <p className={`flex flex-wrap gap-x-2 ${className}`}>
      {text.split(" ").map((word, idx) => (
        <motion.span
          key={idx}
          initial={{ opacity: 0, y: 12, filter: "blur(10px)" }}
          whileInView={{ opacity: 1, y: 0, filter: "blur(0px)" }}
          viewport={{ once: true, amount: 0.6 }}
          transition={{ duration: 0.5, delay: idx * 0.06, ease: "easeOut" }}
        >
          {word}
        </motion.span>
      ))}
    </p>
  );
}
""",
    },
    {
        "id": "shiny-text",
        "name": "ShinyText",
        "category": "Text",
        "source": "React Bits",
        "description": "Metallic light sweep across muted text — zero JS animation cost.",
        "deps": "Pure CSS · Tailwind",
        "filename": "ShinyText.tsx",
        "code": """export function ShinyText({ text, className = "" }: { text: string; className?: string }) {
  return (
    <span
      className={`inline-block bg-clip-text text-transparent bg-[length:200%_100%] animate-[shimmer_3.2s_linear_infinite] ${className}`}
      style={{
        backgroundImage:
          "linear-gradient(110deg, #94a3b8 38%, #f8fafc 50%, #94a3b8 62%)",
      }}
    >
      {text}
      <style>{`@keyframes shimmer { 0% { background-position: 100% 0; } 100% { background-position: -100% 0; } }`}</style>
    </span>
  );
}
""",
    },
    {
        "id": "decrypted-text",
        "name": "DecryptedText",
        "category": "Text",
        "source": "React Bits",
        "description": "Cyber-terminal character scramble that resolves on hover or mount.",
        "deps": "React · Tailwind",
        "filename": "DecryptedText.tsx",
        "code": """import { useEffect, useState } from "react";

const CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%&*";

export function DecryptedText({ text, className = "" }: { text: string; className?: string }) {
  const [display, setDisplay] = useState(text);

  const run = () => {
    let frame = 0;
    const id = window.setInterval(() => {
      setDisplay(
        text
          .split("")
          .map((ch, idx) => (idx < frame ? ch : ch === " " ? " " : CHARS[Math.floor(Math.random() * CHARS.length)]))
          .join("")
      );
      frame += 0.5;
      if (frame >= text.length) window.clearInterval(id);
    }, 28);
  };

  useEffect(() => { run(); }, [text]);

  return (
    <span onMouseEnter={run} className={`font-mono tracking-tight cursor-default ${className}`}>
      {display}
    </span>
  );
}
""",
    },
    # ─── CARDS & SURFACES ───
    {
        "id": "spotlight-card",
        "name": "SpotlightCard",
        "category": "Cards",
        "source": "React Bits",
        "description": "Cursor-tracking radial spotlight glow on a dark obsidian surface.",
        "deps": "React · Tailwind",
        "filename": "SpotlightCard.tsx",
        "code": """import { useState, type ReactNode, type MouseEvent } from "react";

export function SpotlightCard({
  children,
  className = "",
  spotlightColor = "rgba(56, 189, 248, 0.22)",
}: {
  children: ReactNode;
  className?: string;
  spotlightColor?: string;
}) {
  const [pos, setPos] = useState({ x: 0, y: 0, opacity: 0 });

  const onMove = (e: MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    setPos({ x: e.clientX - rect.left, y: e.clientY - rect.top, opacity: 1 });
  };

  return (
    <div
      onMouseMove={onMove}
      onMouseLeave={() => setPos((p) => ({ ...p, opacity: 0 }))}
      className={`relative overflow-hidden rounded-2xl border border-white/10 bg-[#0b101c] p-6 ${className}`}
    >
      <div
        className="pointer-events-none absolute -inset-px transition-opacity duration-300"
        style={{
          opacity: pos.opacity,
          background: `radial-gradient(420px circle at ${pos.x}px ${pos.y}px, ${spotlightColor}, transparent 65%)`,
        }}
      />
      <div className="relative z-10">{children}</div>
    </div>
  );
}
""",
    },
    {
        "id": "tilted-card",
        "name": "TiltedCard",
        "category": "Cards",
        "source": "React Bits",
        "description": "3D perspective tilt card with smooth mouse spring physics.",
        "deps": "React · Tailwind",
        "filename": "TiltedCard.tsx",
        "code": """import { useState, type ReactNode, type MouseEvent } from "react";

export function TiltedCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  const [rot, setRot] = useState({ rx: 0, ry: 0 });

  const onMove = (e: MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - r.left) / r.width - 0.5;
    const py = (e.clientY - r.top) / r.height - 0.5;
    setRot({ rx: -py * 14, ry: px * 14 });
  };

  return (
    <div style={{ perspective: 900 }}>
      <div
        onMouseMove={onMove}
        onMouseLeave={() => setRot({ rx: 0, ry: 0 })}
        style={{
          transform: `rotateX(${rot.rx}deg) rotateY(${rot.ry}deg)`,
          transition: "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        className={`rounded-2xl border border-white/10 bg-slate-950/80 p-6 shadow-2xl ${className}`}
      >
        {children}
      </div>
    </div>
  );
}
""",
    },
    {
        "id": "border-beam-card",
        "name": "BorderBeamCard",
        "category": "Cards",
        "source": "Motion / Obsidian",
        "description": "Conic-gradient animated light beam orbiting a double-bezel glass card.",
        "deps": "Pure CSS · Tailwind",
        "filename": "BorderBeamCard.tsx",
        "code": """import type { ReactNode } from "react";

export function BorderBeamCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <div className={`relative rounded-[22px] p-[1.5px] overflow-hidden ${className}`}>
      <div
        className="absolute inset-[-100%] animate-[spin_5s_linear_infinite]"
        style={{
          background:
            "conic-gradient(from 0deg, transparent 0 280deg, #38bdf8 320deg, #818cf8 345deg, transparent 360deg)",
        }}
      />
      <div className="relative z-10 h-full w-full rounded-[20.5px] bg-[#080d18] p-6">
        {children}
      </div>
    </div>
  );
}
""",
    },
    {
        "id": "double-bezel-card",
        "name": "DoubleBezelCard",
        "category": "Cards",
        "source": "Motion / Obsidian",
        "description": "Concentric outer/inner machined bezel container (22px -> 17px radius).",
        "deps": "Tailwind",
        "filename": "DoubleBezelCard.tsx",
        "code": """import type { ReactNode } from "react";

export function DoubleBezelCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <div className={`rounded-[22px] border border-sky-200/15 bg-[#080b14]/90 p-1.5 shadow-2xl ${className}`}>
      <div className="rounded-[17px] border border-white/[0.06] bg-[#0d1220]/80 p-5">
        {children}
      </div>
    </div>
  );
}
""",
    },
    # ─── NAVIGATION & DOCK ───
    {
        "id": "macos-dock",
        "name": "FloatingDock",
        "category": "Navigation",
        "source": "React Bits",
        "description": "Magnifying glass bottom dock with cursor-proximity scale interpolation.",
        "deps": "framer-motion · Tailwind",
        "filename": "FloatingDock.tsx",
        "code": """import { motion } from "framer-motion";
import type { ReactNode } from "react";

export interface DockItem {
  id: string;
  label: string;
  icon: ReactNode;
  onClick: () => void;
}

export function FloatingDock({ items }: { items: DockItem[] }) {
  return (
    <div className="fixed bottom-4 left-1/2 -translate-x-1/2 flex items-end gap-2 rounded-2xl border border-white/15 bg-[#090d16]/85 px-3 py-2 backdrop-blur-xl shadow-2xl">
      {items.map((item) => (
        <motion.button
          key={item.id}
          whileHover={{ scale: 1.28, y: -6 }}
          whileTap={{ scale: 0.96 }}
          transition={{ type: "spring", stiffness: 420, damping: 24 }}
          onClick={item.onClick}
          title={item.label}
          className="flex h-11 w-11 items-center justify-center rounded-xl bg-white/[0.06] text-slate-100 hover:bg-sky-400/20"
        >
          {item.icon}
        </motion.button>
      ))}
    </div>
  );
}
""",
    },
    {
        "id": "glass-navbar",
        "name": "GlassNavbar",
        "category": "Navigation",
        "source": "Motion / Obsidian",
        "description": "Sticky floating pill navigation bar with CTA and active state.",
        "deps": "Tailwind",
        "filename": "GlassNavbar.tsx",
        "code": """export function GlassNavbar({
  brand = "Vetra",
  links = ["Features", "Components", "Pricing", "Docs"],
}: {
  brand?: string;
  links?: string[];
}) {
  return (
    <header className="sticky top-4 z-50 mx-auto flex max-w-4xl items-center justify-between rounded-full border border-white/10 bg-[#080c16]/80 px-5 py-2.5 backdrop-blur-xl shadow-xl">
      <span className="font-semibold tracking-tight text-white">{brand}</span>
      <nav className="hidden md:flex items-center gap-6 text-sm text-slate-300">
        {links.map((l) => (
          <a key={l} href={`#${l.toLowerCase()}`} className="transition hover:text-sky-300">
            {l}
          </a>
        ))}
      </nav>
      <a
        href="#start"
        className="rounded-full bg-sky-500 px-4 py-1.5 text-xs font-medium text-slate-950 transition hover:bg-sky-400"
      >
        Get Started
      </a>
    </header>
  );
}
""",
    },
    {
        "id": "command-palette",
        "name": "CommandPalette",
        "category": "Navigation",
        "source": "Shadcn / Radix",
        "description": "Cmd+K / Ctrl+K keyboard-first search modal with instant filtering.",
        "deps": "React · Tailwind",
        "filename": "CommandPalette.tsx",
        "code": """import { useEffect, useState } from "react";

export interface CmdAction {
  id: string;
  label: string;
  shortcut?: string;
  run: () => void;
}

export function CommandPalette({ actions }: { actions: CmdAction[] }) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((v) => !v);
      } else if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!open) return null;
  const filtered = actions.filter((a) => a.label.toLowerCase().includes(q.toLowerCase()));

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 pt-24 backdrop-blur-sm" onClick={() => setOpen(false)}>
      <div className="w-full max-w-lg rounded-2xl border border-white/15 bg-[#0a0f1c] p-3 shadow-2xl" onClick={(e) => e.stopPropagation()}>
        <input
          autoFocus
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="Type a command or search..."
          className="w-full rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-2.5 text-sm text-white outline-none focus:border-sky-400"
        />
        <div className="mt-2 max-h-64 overflow-y-auto space-y-1">
          {filtered.map((a) => (
            <button
              key={a.id}
              onClick={() => { a.run(); setOpen(false); }}
              className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-sm text-slate-200 hover:bg-sky-500/20"
            >
              <span>{a.label}</span>
              {a.shortcut && <kbd className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-sky-300">{a.shortcut}</kbd>}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
""",
    },
    {
        "id": "segmented-tabs",
        "name": "AnimatedTabs",
        "category": "Navigation",
        "source": "Shadcn / Radix",
        "description": "Spring-gliding shared-layout pill indicator tabs (Framer Motion layoutId).",
        "deps": "framer-motion · Tailwind",
        "filename": "AnimatedTabs.tsx",
        "code": """import { motion } from "framer-motion";
import { useState } from "react";

export function AnimatedTabs({
  tabs,
  onChange,
}: {
  tabs: string[];
  onChange?: (tab: string) => void;
}) {
  const [active, setActive] = useState(tabs[0]);
  return (
    <div className="inline-flex rounded-xl border border-white/10 bg-black/40 p-1">
      {tabs.map((tab) => {
        const isOn = active === tab;
        return (
          <button
            key={tab}
            onClick={() => { setActive(tab); onChange?.(tab); }}
            className="relative rounded-lg px-4 py-1.5 text-xs font-medium text-slate-200"
          >
            {isOn && (
              <motion.span
                layoutId="vetra-tab-pill"
                transition={{ type: "spring", stiffness: 450, damping: 32 }}
                className="absolute inset-0 rounded-lg bg-sky-500/25 border border-sky-400/40"
              />
            )}
            <span className="relative z-10">{tab}</span>
          </button>
        );
      })}
    </div>
  );
}
""",
    },
    # ─── BACKGROUNDS ───
    {
        "id": "aurora-bg",
        "name": "AuroraBackground",
        "category": "Backgrounds",
        "source": "React Bits",
        "description": "GPU-lightweight flowing obsidian aurora gradient backdrop.",
        "deps": "Pure CSS · Tailwind",
        "filename": "AuroraBackground.tsx",
        "code": """import type { ReactNode } from "react";

export function AuroraBackground({ children }: { children: ReactNode }) {
  return (
    <div className="relative min-h-screen overflow-hidden bg-[#060912] text-white">
      <div
        className="pointer-events-none absolute -top-40 left-1/2 h-[540px] w-[960px] -translate-x-1/2 rounded-full opacity-35 blur-[120px]"
        style={{
          background:
            "radial-gradient(circle at 30% 40%, #38bdf8, transparent 60%), radial-gradient(circle at 70% 50%, #6366f1, transparent 60%)",
        }}
      />
      <div className="relative z-10">{children}</div>
    </div>
  );
}
""",
    },
    {
        "id": "dot-grid-bg",
        "name": "DotGridBackground",
        "category": "Backgrounds",
        "source": "React Bits",
        "description": "Subtle radial-masked architectural dot grid for SaaS heroes.",
        "deps": "Pure CSS · Tailwind",
        "filename": "DotGridBackground.tsx",
        "code": """import type { ReactNode } from "react";

export function DotGridBackground({ children }: { children: ReactNode }) {
  return (
    <div className="relative min-h-[420px] bg-[#070a13] overflow-hidden">
      <div
        className="pointer-events-none absolute inset-0 opacity-40"
        style={{
          backgroundImage: "radial-gradient(rgba(148,163,184,0.35) 1px, transparent 1px)",
          backgroundSize: "24px 24px",
          maskImage: "radial-gradient(ellipse at center, black 45%, transparent 80%)",
        }}
      />
      <div className="relative z-10">{children}</div>
    </div>
  );
}
""",
    },
    {
        "id": "particles-canvas",
        "name": "ParticlesCanvas",
        "category": "Backgrounds",
        "source": "React Bits",
        "description": "Zero-dependency HTML5 Canvas drifting starfield with smooth 60fps loop.",
        "deps": "React · Canvas",
        "filename": "ParticlesCanvas.tsx",
        "code": """import { useEffect, useRef } from "react";

export function ParticlesCanvas({ count = 65 }: { count?: number }) {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    const resize = () => { c.width = c.offsetWidth; c.height = c.offsetHeight; };
    resize();
    window.addEventListener("resize", resize);
    const pts = Array.from({ length: count }, () => ({
      x: Math.random() * c.width,
      y: Math.random() * c.height,
      vx: (Math.random() - 0.5) * 0.35,
      vy: (Math.random() - 0.5) * 0.35,
      r: Math.random() * 1.6 + 0.5,
    }));
    let raf = 0;
    const draw = () => {
      ctx.clearRect(0, 0, c.width, c.height);
      ctx.fillStyle = "rgba(125, 211, 252, 0.55)";
      for (const p of pts) {
        p.x = (p.x + p.vx + c.width) % c.width;
        p.y = (p.y + p.vy + c.height) % c.height;
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
      raf = requestAnimationFrame(draw);
    };
    draw();
    return () => { cancelAnimationFrame(raf); window.removeEventListener("resize", resize); };
  }, [count]);

  return <canvas ref={ref} className="pointer-events-none absolute inset-0 h-full w-full" />;
}
""",
    },
    # ─── INTERACTIVE ───
    {
        "id": "magnet-button",
        "name": "MagnetButton",
        "category": "Interactive",
        "source": "React Bits",
        "description": "Magnetic cursor-attraction wrapper for primary CTAs and icons.",
        "deps": "React · Tailwind",
        "filename": "MagnetButton.tsx",
        "code": """import { useState, type ReactNode, type MouseEvent } from "react";

export function MagnetButton({
  children,
  onClick,
  strength = 0.28,
}: {
  children: ReactNode;
  onClick?: () => void;
  strength?: number;
}) {
  const [offset, setOffset] = useState({ x: 0, y: 0 });

  const onMove = (e: MouseEvent<HTMLButtonElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    setOffset({
      x: (e.clientX - (r.left + r.width / 2)) * strength,
      y: (e.clientY - (r.top + r.height / 2)) * strength,
    });
  };

  return (
    <button
      onMouseMove={onMove}
      onMouseLeave={() => setOffset({ x: 0, y: 0 })}
      onClick={onClick}
      style={{
        transform: `translate(${offset.x}px, ${offset.y}px)`,
        transition: "transform 160ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
      className="rounded-full bg-sky-500 px-6 py-3 text-sm font-semibold text-slate-950 shadow-lg shadow-sky-500/25 hover:bg-sky-400"
    >
      {children}
    </button>
  );
}
""",
    },
    {
        "id": "animated-list",
        "name": "AnimatedList",
        "category": "Interactive",
        "source": "React Bits",
        "description": "Staggered entrance list for notifications, activity feeds, or tasks.",
        "deps": "framer-motion · Tailwind",
        "filename": "AnimatedList.tsx",
        "code": """import { motion } from "framer-motion";

export function AnimatedList({ items }: { items: { id: string; title: string; meta: string }[] }) {
  return (
    <div className="space-y-2">
      {items.map((item, i) => (
        <motion.div
          key={item.id}
          initial={{ opacity: 0, x: -16 }}
          animate={{ opacity: 1, x: 0 }}
          transition={{ duration: 0.35, delay: i * 0.06, ease: [0.22, 1, 0.36, 1] }}
          className="flex items-center justify-between rounded-xl border border-white/10 bg-white/[0.04] px-4 py-3"
        >
          <span className="text-sm font-medium text-white">{item.title}</span>
          <span className="text-xs text-slate-400">{item.meta}</span>
        </motion.div>
      ))}
    </div>
  );
}
""",
    },
    {
        "id": "glass-modal",
        "name": "GlassDialog",
        "category": "Interactive",
        "source": "Shadcn / Radix",
        "description": "Accessible Esc-dismissible modal dialog with frosted obsidian backdrop.",
        "deps": "React · Tailwind",
        "filename": "GlassDialog.tsx",
        "code": """import { useEffect, type ReactNode } from "react";

export function GlassDialog({
  open,
  title,
  onClose,
  children,
}: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  useEffect(() => {
    const fn = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    if (open) window.addEventListener("keydown", fn);
    return () => window.removeEventListener("keydown", fn);
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-md" onClick={onClose}>
      <div className="w-full max-w-md rounded-2xl border border-white/15 bg-[#0a0f1c] p-6 shadow-2xl" onClick={(e) => e.stopPropagation()}>
        <div className="mb-4 flex items-center justify-between">
          <h3 className="text-base font-semibold text-white">{title}</h3>
          <button onClick={onClose} className="rounded-lg px-2 py-1 text-slate-400 hover:bg-white/10 hover:text-white">×</button>
        </div>
        {children}
      </div>
    </div>
  );
}
""",
    },
    {
        "id": "toast-stack",
        "name": "ToastStack",
        "category": "Interactive",
        "source": "Shadcn / Radix",
        "description": "Bottom-right glass notification toast stack with auto-dismiss hook.",
        "deps": "React · Tailwind",
        "filename": "ToastStack.tsx",
        "code": """import { useState } from "react";

export function useToasts() {
  const [toasts, setToasts] = useState<{ id: number; text: string }[]>([]);
  const push = (text: string) => {
    const id = Date.now();
    setToasts((t) => [...t, { id, text }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 3200);
  };
  return { toasts, push };
}

export function ToastStack({ toasts }: { toasts: { id: number; text: string }[] }) {
  return (
    <div className="fixed bottom-5 right-5 z-50 flex flex-col gap-2">
      {toasts.map((t) => (
        <div key={t.id} className="rounded-xl border border-sky-400/30 bg-[#0b1222]/95 px-4 py-2.5 text-sm text-white shadow-xl backdrop-blur-lg">
          {t.text}
        </div>
      ))}
    </div>
  );
}
""",
    },
    {
        "id": "infinite-marquee",
        "name": "InfiniteMarquee",
        "category": "Interactive",
        "source": "React Bits",
        "description": "Seamless edge-faded horizontal logo/tech ticker with hover pause.",
        "deps": "Pure CSS · Tailwind",
        "filename": "InfiniteMarquee.tsx",
        "code": """export function InfiniteMarquee({ items }: { items: string[] }) {
  return (
    <div className="group relative overflow-hidden [mask-image:linear-gradient(to_right,transparent,black_12%,black_88%,transparent)]">
      <div className="flex w-max gap-6 animate-[marquee_20s_linear_infinite] group-hover:[animation-play-state:paused]">
        {[...items, ...items].map((label, idx) => (
          <span key={idx} className="rounded-full border border-white/10 bg-white/[0.04] px-4 py-2 text-xs text-slate-300">
            {label}
          </span>
        ))}
      </div>
      <style>{`@keyframes marquee { from { transform: translateX(0); } to { transform: translateX(-50%); } }`}</style>
    </div>
  );
}
""",
    },
    # ─── LAYOUTS ───
    {
        "id": "bento-grid",
        "name": "BentoGrid",
        "category": "Layouts",
        "source": "Motion / Obsidian",
        "description": "Asymmetric 12-column responsive bento feature showcase layout.",
        "deps": "Tailwind",
        "filename": "BentoGrid.tsx",
        "code": """import type { ReactNode } from "react";

export function BentoGrid({ children }: { children: ReactNode }) {
  return <div className="grid grid-cols-1 gap-4 md:grid-cols-12">{children}</div>;
}

export function BentoCell({
  span = "md:col-span-4",
  title,
  desc,
  children,
}: {
  span?: string;
  title: string;
  desc: string;
  children?: ReactNode;
}) {
  return (
    <div className={`${span} rounded-2xl border border-white/10 bg-[#0b101d] p-6 flex flex-col justify-between`}>
      <div>
        <h3 className="text-base font-semibold text-white">{title}</h3>
        <p className="mt-1 text-xs text-slate-400">{desc}</p>
      </div>
      {children && <div className="mt-4">{children}</div>}
    </div>
  );
}
""",
    },
    {
        "id": "pricing-grid",
        "name": "PricingGrid",
        "category": "Layouts",
        "source": "Shadcn / Radix",
        "description": "Clean 3-tier SaaS pricing section with highlighted focal plan.",
        "deps": "Tailwind",
        "filename": "PricingGrid.tsx",
        "code": """export interface Tier {
  name: string;
  price: string;
  featured?: boolean;
  features: string[];
}

export function PricingGrid({ tiers }: { tiers: Tier[] }) {
  return (
    <div className="grid gap-6 md:grid-cols-3">
      {tiers.map((t) => (
        <div
          key={t.name}
          className={`rounded-2xl border p-6 ${
            t.featured
              ? "border-sky-400/50 bg-sky-950/20 shadow-xl shadow-sky-500/10"
              : "border-white/10 bg-[#0b101c]"
          }`}
        >
          <p className="text-sm font-medium text-sky-300">{t.name}</p>
          <p className="mt-2 text-3xl font-bold text-white">{t.price}</p>
          <ul className="mt-5 space-y-2 text-xs text-slate-300">
            {t.features.map((f) => <li key={f}>✓ {f}</li>)}
          </ul>
          <button className={`mt-6 w-full rounded-xl py-2.5 text-xs font-semibold ${t.featured ? "bg-sky-400 text-slate-950" : "bg-white/10 text-white hover:bg-white/15"}`}>
            Choose {t.name}
          </button>
        </div>
      ))}
    </div>
  );
}
""",
    },
    {
        "id": "data-table",
        "name": "DataTable",
        "category": "Layouts",
        "source": "Shadcn / Radix",
        "description": "Searchable responsive admin data table with tabular numeric alignment.",
        "deps": "React · Tailwind",
        "filename": "DataTable.tsx",
        "code": """import { useState } from "react";

export function DataTable<T extends Record<string, string | number>>({
  columns,
  rows,
}: {
  columns: { key: keyof T; label: string }[];
  rows: T[];
}) {
  const [q, setQ] = useState("");
  const filtered = rows.filter((r) =>
    Object.values(r).some((v) => String(v).toLowerCase().includes(q.toLowerCase()))
  );
  return (
    <div className="rounded-2xl border border-white/10 bg-[#0b101c] p-4">
      <input
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder="Filter rows..."
        className="mb-3 w-full max-w-xs rounded-xl border border-white/10 bg-white/[0.04] px-3 py-1.5 text-xs text-white outline-none focus:border-sky-400"
      />
      <div className="overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-white/10 text-slate-400">
            <tr>{columns.map((c) => <th key={String(c.key)} className="px-3 py-2">{c.label}</th>)}</tr>
          </thead>
          <tbody className="divide-y divide-white/[0.06] text-slate-200 tabular-nums">
            {filtered.map((r, i) => (
              <tr key={i} className="hover:bg-white/[0.03]">
                {columns.map((c) => <td key={String(c.key)} className="px-3 py-2.5">{String(r[c.key])}</td>)}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}
""",
    },
    {
        "id": "skeleton-shimmer",
        "name": "SkeletonShimmer",
        "category": "Layouts",
        "source": "Shadcn / Radix",
        "description": "Zero-CLS loading skeleton block with soft obsidian pulse.",
        "deps": "Tailwind",
        "filename": "SkeletonShimmer.tsx",
        "code": """export function SkeletonCard() {
  return (
    <div className="rounded-2xl border border-white/10 bg-[#0b101c] p-5 space-y-3 animate-pulse">
      <div className="h-4 w-1/3 rounded-md bg-white/10" />
      <div className="h-3 w-full rounded-md bg-white/[0.07]" />
      <div className="h-3 w-4/5 rounded-md bg-white/[0.07]" />
    </div>
  );
}
""",
    },
]

os.makedirs(OUT_DIR, exist_ok=True)
with open(os.path.join(OUT_DIR, "components.json"), "w", encoding="utf-8") as f:
    json.dump(COMPONENTS, f, indent=2)

for comp in COMPONENTS:
    with open(os.path.join(TSX_DIR, comp["filename"]), "w", encoding="utf-8") as f:
        f.write(comp["code"])

print(f"Baked {len(COMPONENTS)} offline UI/UX components into {OUT_DIR}")
