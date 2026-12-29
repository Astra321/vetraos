import { useEffect, useState } from "react";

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
