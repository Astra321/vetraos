import { motion } from "framer-motion";

export function AnimatedList({ items }: { items: { id: string; title: string; meta: string }[] }) {
  return (
    <div className="space-y-2">
      {items.map((item, i) => (
        <motion.div
          key={item.id}
          initial={{ opacity: 0, x: -16 }}
          animate={{ opacity: 1, x: 0 }}
          transition={{ duration: 0.35, delay: i * 0.06, ease: [0.22, 1, 0.36, 1] }}
          className="flex items-center justify-between rounded-xl border border-white/10 bg-white/[0.04] px-4 py-3"
        >
          <span className="text-sm font-medium text-white">{item.title}</span>
          <span className="text-xs text-slate-400">{item.meta}</span>
        </motion.div>
      ))}
    </div>
  );
}
