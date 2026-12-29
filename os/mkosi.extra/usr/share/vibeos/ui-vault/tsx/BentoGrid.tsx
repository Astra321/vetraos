import type { ReactNode } from "react";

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
