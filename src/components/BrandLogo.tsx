export function BrandLogo() {
  return (
    <div className="inline-flex select-none items-center gap-2.5">
      <svg
        viewBox="0 0 64 64"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        className="h-7 w-7 shrink-0"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id="ct-glass-bg" x1="6" y1="4" x2="58" y2="60" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#1E1E24" />
            <stop offset="100%" stopColor="#0E0E11" />
          </linearGradient>
          <linearGradient id="ct-glass-ring" x1="2" y1="2" x2="62" y2="62" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#10B981" stopOpacity="0.8" />
            <stop offset="100%" stopColor="#F4F4F5" stopOpacity="0.2" />
          </linearGradient>
        </defs>
        <rect x="2.5" y="2.5" width="59" height="59" rx="16" fill="url(#ct-glass-bg)" />
        <rect x="2.5" y="2.5" width="59" height="59" rx="16" stroke="url(#ct-glass-ring)" strokeWidth="2.2" />
        <rect x="19" y="34" width="6" height="14" rx="2.5" fill="#A1A1AA" fillOpacity="0.55" />
        <rect x="29" y="26" width="6" height="22" rx="2.5" fill="#10B981" fillOpacity="0.85" />
        <rect x="39" y="18" width="6" height="30" rx="2.5" fill="#F4F4F5" />
      </svg>

      <span className="text-[19px] font-bold tracking-[-0.025em] text-[#F4F4F5]">
        CineTracker
      </span>
    </div>
  );
}
