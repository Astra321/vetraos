export function ShinyText({ text, className = "" }: { text: string; className?: string }) {
  return (
    <span
      className={`inline-block bg-clip-text text-transparent bg-[length:200%_100%] animate-[shimmer_3.2s_linear_infinite] ${className}`}
      style={{
        backgroundImage:
          "linear-gradient(110deg, #94a3b8 38%, #f8fafc 50%, #94a3b8 62%)",
      }}
    >
      {text}
      <style>{`@keyframes shimmer { 0% { background-position: 100% 0; } 100% { background-position: -100% 0; } }`}</style>
    </span>
  );
}
