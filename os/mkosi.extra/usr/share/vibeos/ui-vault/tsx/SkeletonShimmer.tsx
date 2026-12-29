export function SkeletonCard() {
  return (
    <div className="rounded-2xl border border-white/10 bg-[#0b101c] p-5 space-y-3 animate-pulse">
      <div className="h-4 w-1/3 rounded-md bg-white/10" />
      <div className="h-3 w-full rounded-md bg-white/[0.07]" />
      <div className="h-3 w-4/5 rounded-md bg-white/[0.07]" />
    </div>
  );
}
