import { motion } from "framer-motion";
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
