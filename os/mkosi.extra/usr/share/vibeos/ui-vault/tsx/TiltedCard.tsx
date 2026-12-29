import { useState, type ReactNode, type MouseEvent } from "react";

export function TiltedCard({ children, className = "" }: { children: ReactNode; className?: string }) {
  const [rot, setRot] = useState({ rx: 0, ry: 0 });

  const onMove = (e: MouseEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - r.left) / r.width - 0.5;
    const py = (e.clientY - r.top) / r.height - 0.5;
    setRot({ rx: -py * 14, ry: px * 14 });
  };

  return (
    <div style={{ perspective: 900 }}>
      <div
        onMouseMove={onMove}
        onMouseLeave={() => setRot({ rx: 0, ry: 0 })}
        style={{
          transform: `rotateX(${rot.rx}deg) rotateY(${rot.ry}deg)`,
          transition: "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        className={`rounded-2xl border border-white/10 bg-slate-950/80 p-6 shadow-2xl ${className}`}
      >
        {children}
      </div>
    </div>
  );
}
