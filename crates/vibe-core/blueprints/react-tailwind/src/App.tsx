import { Plus } from "lucide-react";
import { create } from "zustand";

const useCounter = create<{ count: number; add: () => void }>()((set) => ({
  count: 0,
  add: () => set((state) => ({ count: state.count + 1 })),
}));

export function App() {
  const { count, add } = useCounter();
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-6 bg-slate-950 text-white">
      <h1 className="text-4xl font-bold">__NAME__</h1>
      <button
        type="button"
        onClick={add}
        className="flex items-center gap-2 rounded-lg bg-sky-600 px-4 py-2 hover:bg-sky-500"
      >
        <Plus size={18} aria-hidden /> Count: {count}
      </button>
    </main>
  );
}
