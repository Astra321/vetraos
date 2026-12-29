import type { ReactNode } from "react";

export function DoubleBezelCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <div className={`rounded-[22px] border border-sky-200/15 bg-[#080b14]/90 p-1.5 shadow-2xl ${className}`}>
      <div className="rounded-[17px] border border-white/[0.06] bg-[#0d1220]/80 p-5">
        {children}
      </div>
    </div>
  );
}
