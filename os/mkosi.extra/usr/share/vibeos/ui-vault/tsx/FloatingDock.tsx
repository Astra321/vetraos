import { motion } from "framer-motion";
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
