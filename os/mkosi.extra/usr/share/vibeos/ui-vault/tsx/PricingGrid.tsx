export interface Tier {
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
