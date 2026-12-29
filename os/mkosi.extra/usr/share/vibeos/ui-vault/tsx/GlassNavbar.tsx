export function GlassNavbar({
  brand = "Vetra",
  links = ["Features", "Components", "Pricing", "Docs"],
}: {
  brand?: string;
  links?: string[];
}) {
  return (
    <header className="sticky top-4 z-50 mx-auto flex max-w-4xl items-center justify-between rounded-full border border-white/10 bg-[#080c16]/80 px-5 py-2.5 backdrop-blur-xl shadow-xl">
      <span className="font-semibold tracking-tight text-white">{brand}</span>
      <nav className="hidden md:flex items-center gap-6 text-sm text-slate-300">
        {links.map((l) => (
          <a key={l} href={`#${l.toLowerCase()}`} className="transition hover:text-sky-300">
            {l}
          </a>
        ))}
      </nav>
      <a
        href="#start"
        className="rounded-full bg-sky-500 px-4 py-1.5 text-xs font-medium text-slate-950 transition hover:bg-sky-400"
      >
        Get Started
      </a>
    </header>
  );
}
