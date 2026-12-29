import type { ReactNode } from "react";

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
