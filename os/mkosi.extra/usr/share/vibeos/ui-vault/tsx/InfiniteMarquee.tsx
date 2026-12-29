export function InfiniteMarquee({ items }: { items: string[] }) {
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
