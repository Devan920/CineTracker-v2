export function BrandLogo() {
  return (
    <div className="inline-flex items-center gap-2 select-none">
      <svg
        viewBox="0 0 64 64"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        className="h-8 w-8 shrink-0"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="ctm-bg" x1="6" y1="4" x2="58" y2="60" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#161C2C" />
            <stop offset="100%" stopColor="#090C14" />
          </linearGradient>
          <linearGradient id="ctm-border" x1="2" y1="2" x2="62" y2="62" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#F59E0B" />
            <stop offset="100%" stopColor="#10B981" />
          </linearGradient>
          <linearGradient id="ctm-gold" x1="12" y1="14" x2="42" y2="52" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#FDE68A" />
            <stop offset="100%" stopColor="#D97706" />
          </linearGradient>
          <linearGradient id="ctm-em" x1="25" y1="24" x2="45" y2="47" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#34D399" />
            <stop offset="100%" stopColor="#10B981" />
          </linearGradient>
        </defs>
        <rect x="2.5" y="2.5" width="59" height="59" rx="14.5" fill="url(#ctm-bg)" />
        <rect x="2.5" y="2.5" width="59" height="59" rx="14.5" stroke="url(#ctm-border)" strokeWidth="2.4" />
        <path d="M 41 18.5 A 16.5 16.5 0 1 0 41 46" stroke="url(#ctm-gold)" strokeWidth="4.6" strokeLinecap="round" />
        <rect x="25.5" y="34" width="4.5" height="9.5" rx="1.4" fill="url(#ctm-em)" />
        <rect x="32.5" y="29" width="4.5" height="14.5" rx="1.4" fill="url(#ctm-em)" />
        <rect x="39.5" y="23.5" width="4.5" height="20" rx="1.4" fill="url(#ctm-gold)" />
        <path d="M 24.5 29.5 L 33.5 23 L 46.5 14" stroke="#34D399" strokeWidth="2.7" strokeLinecap="round" strokeLinejoin="round" />
        <path d="M 40.5 13.5 L 47.5 13.2 L 46.8 20.2" stroke="#FDE047" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
      </svg>

      <div className="leading-none">
        <span className="font-display text-[15px] font-bold tracking-[0.03em]">
          <span className="text-zinc-50">CINE</span>
          <span className="text-amber-400">TRACKER</span>
        </span>
        <span className="ml-1.5 rounded border border-emerald-500/35 bg-emerald-500/10 px-1 py-0.5 font-mono text-[8px] font-bold uppercase tracking-wider text-emerald-300">
          LIVE
        </span>
      </div>
    </div>
  );
}
