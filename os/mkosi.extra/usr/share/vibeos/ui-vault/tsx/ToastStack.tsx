import { useState } from "react";

export function useToasts() {
  const [toasts, setToasts] = useState<{ id: number; text: string }[]>([]);
  const push = (text: string) => {
    const id = Date.now();
    setToasts((t) => [...t, { id, text }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 3200);
  };
  return { toasts, push };
}

export function ToastStack({ toasts }: { toasts: { id: number; text: string }[] }) {
  return (
    <div className="fixed bottom-5 right-5 z-50 flex flex-col gap-2">
      {toasts.map((t) => (
        <div key={t.id} className="rounded-xl border border-sky-400/30 bg-[#0b1222]/95 px-4 py-2.5 text-sm text-white shadow-xl backdrop-blur-lg">
          {t.text}
        </div>
      ))}
    </div>
  );
}
