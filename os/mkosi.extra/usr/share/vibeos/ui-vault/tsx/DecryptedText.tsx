import { useEffect, useState } from "react";

const CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%&*";

export function DecryptedText({ text, className = "" }: { text: string; className?: string }) {
  const [display, setDisplay] = useState(text);

  const run = () => {
    let frame = 0;
    const id = window.setInterval(() => {
      setDisplay(
        text
          .split("")
          .map((ch, idx) => (idx < frame ? ch : ch === " " ? " " : CHARS[Math.floor(Math.random() * CHARS.length)]))
          .join("")
      );
      frame += 0.5;
      if (frame >= text.length) window.clearInterval(id);
    }, 28);
  };

  useEffect(() => { run(); }, [text]);

  return (
    <span onMouseEnter={run} className={`font-mono tracking-tight cursor-default ${className}`}>
      {display}
    </span>
  );
}
