import { useState } from "react";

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
