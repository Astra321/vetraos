import { useState, type ReactNode, type MouseEvent } from "react";

export function MagnetButton({
  children,
  onClick,
  strength = 0.28,
}: {
  children: ReactNode;
  onClick?: () => void;
  strength?: number;
}) {
  const [offset, setOffset] = useState({ x: 0, y: 0 });

  const onMove = (e: MouseEvent<HTMLButtonElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    setOffset({
      x: (e.clientX - (r.left + r.width / 2)) * strength,
      y: (e.clientY - (r.top + r.height / 2)) * strength,
    });
  };

  return (
    <button
      onMouseMove={onMove}
      onMouseLeave={() => setOffset({ x: 0, y: 0 })}
      onClick={onClick}
      style={{
        transform: `translate(${offset.x}px, ${offset.y}px)`,
        transition: "transform 160ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
      className="rounded-full bg-sky-500 px-6 py-3 text-sm font-semibold text-slate-950 shadow-lg shadow-sky-500/25 hover:bg-sky-400"
    >
      {children}
    </button>
  );
}
