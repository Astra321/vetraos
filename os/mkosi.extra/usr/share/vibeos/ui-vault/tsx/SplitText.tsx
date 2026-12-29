import { motion } from "framer-motion";

interface SplitTextProps {
  text: string;
  className?: string;
  delayStep?: number;
}

export function SplitText({ text, className = "", delayStep = 0.03 }: SplitTextProps) {
  return (
    <span className={`inline-flex flex-wrap ${className}`} aria-label={text}>
      {text.split("").map((char, i) => (
        <motion.span
          key={i}
          initial={{ opacity: 0, y: 24, filter: "blur(6px)" }}
          animate={{ opacity: 1, y: 0, filter: "blur(0px)" }}
          transition={{ duration: 0.45, delay: i * delayStep, ease: [0.22, 1, 0.36, 1] }}
          className="inline-block whitespace-pre"
        >
          {char}
        </motion.span>
      ))}
    </span>
  );
}
